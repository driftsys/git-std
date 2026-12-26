//! JSON version file engines for `package.json` and `deno.json`/`deno.jsonc`.
//!
//! Provides [`JsonVersionFile`] for npm/Node `package.json` files (parsed via
//! `serde_json`) and [`DenoVersionFile`] for Deno manifests (parsed via
//! `jsonc_parser` to support comments).

use std::collections::HashMap;
use std::ops::Range;

use jsonc_parser::ast::Value;
use jsonc_parser::common::Ranged;
use jsonc_parser::errors::ParseError;
use serde::de::{Deserialize, Deserializer, Visitor};
use serde_json::value::RawValue;

use crate::toml_helpers::replace;
use crate::version_file::{VersionFile, VersionFileError};

// ---------------------------------------------------------------------------
// JsonVersionFile (package.json)
// ---------------------------------------------------------------------------

/// Version file engine for `package.json`.
///
/// Uses only the top-level field `version`. All other text stays as it is. The file must
/// be strict JSON, as for npm, but it can start with a byte order mark.
#[derive(Debug, Clone, Copy)]
pub struct JsonVersionFile;

impl VersionFile for JsonVersionFile {
    fn name(&self) -> &str {
        "package.json"
    }

    fn filenames(&self) -> &[&str] {
        &["package.json"]
    }

    fn detect(&self, content: &str) -> bool {
        self.read_version(content).is_some()
    }

    fn read_version(&self, content: &str) -> Option<String> {
        let version = json_field_text(content, "version").ok()??;
        let JsonString(bytes) = serde_json::from_str(version).ok()?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }

    fn write_version(&self, content: &str, new_version: &str) -> Result<String, VersionFileError> {
        let version = json_field_text(content, "version").ok().flatten();
        let version = version
            .filter(|version| version.starts_with('"'))
            .ok_or(VersionFileError::NoVersionField)?;
        // `version` is a part of `content`.
        let start = version.as_ptr() as usize - content.as_ptr() as usize;
        let place = start + 1..start + version.len() - 1;
        Ok(replace(content, place, new_version))
    }
}

/// Why a `package.json` cannot have a version.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum PackageJsonError {
    /// The content is not valid JSON. The message has the cause and the place.
    #[error("{0}")]
    InvalidJson(String),
    /// The content is valid JSON, but not an object.
    #[error("it is not an object")]
    NotAnObject,
}

/// Whether [`JsonVersionFile`] can parse `content`, as npm can. A value that is not an
/// object is valid too, but an empty file is not.
pub fn is_valid_json(content: &str) -> bool {
    serde_json::from_str::<&RawValue>(without_mark(content)).is_ok()
}

/// The text of the value of the top-level field `name` of a `package.json`, for a
/// string with its quotes. As in JavaScript, the last one of several fields counts.
///
/// The other fields can have names and values that npm accepts and `serde_json` cannot
/// convert, such as `"\ud800"` or `1e999`.
///
/// # Errors
///
/// Returns [`PackageJsonError::InvalidJson`] if `content` is not valid JSON, and
/// [`PackageJsonError::NotAnObject`] if it is not an object.
pub fn json_field_text<'a>(
    content: &'a str,
    name: &str,
) -> Result<Option<&'a str>, PackageJsonError> {
    // This checks the names too, which the next step does not.
    let value: &RawValue = serde_json::from_str(without_mark(content))
        .map_err(|error| syntax_error(content, error))?;
    let mut fields: HashMap<JsonString, &RawValue> =
        serde_json::from_str(value.get()).map_err(|_| PackageJsonError::NotAnObject)?;
    let value = fields.remove(&JsonString(name.into()));
    Ok(value.map(RawValue::get))
}

/// The clearest message for `error`, which the parse as a [`RawValue`] gave. The other
/// parses say `trailing comma`, but can fail at an earlier place that is valid JSON.
fn syntax_error(content: &str, error: serde_json::Error) -> PackageJsonError {
    let text = without_mark(content);
    let others = [
        serde_json::from_str::<serde_json::Value>(text).err(),
        serde_json::from_str::<HashMap<JsonString, &RawValue>>(text).err(),
    ];
    let place = (error.line(), error.column());
    let mut others = others.into_iter().flatten();
    let clearer = others.find(|other| (other.line(), other.column()) == place);
    PackageJsonError::InvalidJson(clearer.unwrap_or(error).to_string())
}

/// The bytes of a JSON string. They do not have to be valid UTF-8.
#[derive(PartialEq, Eq, Hash)]
pub(crate) struct JsonString(pub(crate) Vec<u8>);

impl<'de> Deserialize<'de> for JsonString {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Bytes;

        impl Visitor<'_> for Bytes {
            type Value = JsonString;

            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str("a string")
            }

            fn visit_bytes<E>(self, bytes: &[u8]) -> Result<JsonString, E> {
                Ok(JsonString(bytes.to_vec()))
            }
        }

        deserializer.deserialize_bytes(Bytes)
    }
}

// ---------------------------------------------------------------------------
// JSON with comments
// ---------------------------------------------------------------------------

/// Whether the engines for `deno.json`, `deno.jsonc` and `project.json` can parse
/// `content`. An empty file and a value that is not an object are valid too.
pub fn is_valid_jsonc(content: &str) -> bool {
    parse_jsonc(content).is_ok()
}

/// The parser accepts what Deno accepts, such as comments and a trailing comma.
pub(crate) fn parse_jsonc(content: &str) -> Result<Option<Value<'_>>, ParseError> {
    let text = without_mark(content);
    let parsed = jsonc_parser::parse_to_ast(text, &Default::default(), &Default::default());
    parsed.map(|parsed| parsed.value)
}

/// `content` without a byte order mark, which the parser does not accept.
pub(crate) fn without_mark(content: &str) -> &str {
    content.strip_prefix('\u{feff}').unwrap_or(content)
}

/// The string in the top-level field `version`, and the place of the text between its
/// quotes. As in JavaScript, the last one of several fields counts. An empty string is
/// not a version.
pub(crate) fn jsonc_version(content: &str) -> Option<(String, Range<usize>)> {
    let Some(Value::Object(object)) = parse_jsonc(content).ok()? else {
        return None;
    };
    let mut fields = object.properties.iter().rev();
    let field = fields.find(|field| field.name.as_str() == "version")?;
    let version = field.value.as_string_lit()?;
    let offset = content.len() - without_mark(content).len();
    let place = offset + version.start() + 1..offset + version.end() - 1;
    (!version.value.is_empty()).then(|| (version.value.to_string(), place))
}

/// Replace the version that [`jsonc_version`] finds.
pub(crate) fn write_jsonc_version(
    content: &str,
    new_version: &str,
) -> Result<String, VersionFileError> {
    let (_, place) = jsonc_version(content).ok_or(VersionFileError::NoVersionField)?;
    Ok(replace(content, place, new_version))
}

// ---------------------------------------------------------------------------
// DenoVersionFile (deno.json / deno.jsonc)
// ---------------------------------------------------------------------------

/// Version file engine for `deno.json` and `deno.jsonc`.
///
/// Uses only the top-level field `version`. All other text, also comments, stays as it
/// is.
#[derive(Debug, Clone, Copy)]
pub struct DenoVersionFile;

impl VersionFile for DenoVersionFile {
    fn name(&self) -> &str {
        "deno.json"
    }

    fn filenames(&self) -> &[&str] {
        &["deno.json", "deno.jsonc"]
    }

    fn detect(&self, content: &str) -> bool {
        jsonc_version(content).is_some()
    }

    fn read_version(&self, content: &str) -> Option<String> {
        jsonc_version(content).map(|(version, _)| version)
    }

    fn write_version(&self, content: &str, new_version: &str) -> Result<String, VersionFileError> {
        write_jsonc_version(content, new_version)
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    /// Only the version of the package changes, wherever it stands.
    #[test]
    fn write_changes_only_the_top_level_version() {
        for other in [
            r#""scripts": {"version": "node -e \"0\""}"#,
            r#""devEngines": {"packageManager": {"version": "1.0.0"}}"#,
            r#""version": "0.1.0""#,
        ] {
            let content = format!("{{\n  {other},\n  \"version\" : \"1.0.0\"\n}}\n");
            let expected = format!("{{\n  {other},\n  \"version\" : \"2.0.0\"\n}}\n");
            let result = JsonVersionFile.write_version(&content, "2.0.0");
            assert_eq!(result.unwrap(), expected);
        }
        let without = r#"{"scripts": {"version": "x"}}"#;
        assert!(JsonVersionFile.write_version(without, "2.0.0").is_err());
    }

    // =======================================================================
    // JsonVersionFile
    // =======================================================================

    const PACKAGE_JSON: &str = r#"{
  "name": "my-app",
  "version": "1.2.3",
  "description": "An example package"
}
"#;

    const PACKAGE_JSON_NO_VERSION: &str = r#"{
  "name": "my-app",
  "description": "No version here"
}
"#;

    // --- detect ---

    #[test]
    fn json_detect_with_version() {
        assert!(JsonVersionFile.detect(PACKAGE_JSON));
    }

    #[test]
    fn json_detect_without_version() {
        assert!(!JsonVersionFile.detect(PACKAGE_JSON_NO_VERSION));
    }

    #[test]
    fn json_detect_invalid_json() {
        assert!(!JsonVersionFile.detect("not json at all"));
    }

    // --- read_version ---

    #[test]
    fn json_read_version() {
        assert_eq!(
            JsonVersionFile.read_version(PACKAGE_JSON),
            Some("1.2.3".to_string()),
        );
    }

    #[test]
    fn json_read_version_missing() {
        assert_eq!(JsonVersionFile.read_version(PACKAGE_JSON_NO_VERSION), None);
    }

    // --- write_version ---

    #[test]
    fn json_write_version_updates_value() {
        let result = JsonVersionFile
            .write_version(PACKAGE_JSON, "2.0.0")
            .unwrap();
        assert!(result.contains(r#""version": "2.0.0""#));
    }

    #[test]
    fn json_write_version_preserves_other_fields() {
        let result = JsonVersionFile
            .write_version(PACKAGE_JSON, "2.0.0")
            .unwrap();
        assert!(result.contains(r#""name": "my-app""#));
        assert!(result.contains(r#""description": "An example package""#));
    }

    #[test]
    fn json_write_version_preserves_key_order() {
        let input = r#"{
  "name": "my-app",
  "version": "1.0.0",
  "description": "example",
  "main": "index.js"
}
"#;
        let result = JsonVersionFile.write_version(input, "2.0.0").unwrap();
        // Key order must be identical to the input.
        let expected = r#"{
  "name": "my-app",
  "version": "2.0.0",
  "description": "example",
  "main": "index.js"
}
"#;
        assert_eq!(result, expected);
    }

    #[test]
    fn json_write_version_trailing_newline() {
        let result = JsonVersionFile
            .write_version(PACKAGE_JSON, "2.0.0")
            .unwrap();
        assert!(result.ends_with('\n'));
    }

    #[test]
    fn json_write_version_no_field_returns_error() {
        let err = JsonVersionFile.write_version(PACKAGE_JSON_NO_VERSION, "1.0.0");
        assert!(err.is_err());
    }

    // =======================================================================
    // DenoVersionFile
    // =======================================================================

    const DENO_JSON: &str = r#"{
  "version": "0.5.0",
  "tasks": {
    "dev": "deno run --watch main.ts"
  }
}
"#;

    const DENO_JSONC: &str = r#"{
  // The current release version.
  "version": "0.5.0",
  "tasks": {
    "dev": "deno run --watch main.ts"
  }
}
"#;

    const DENO_NO_VERSION: &str = r#"{
  "tasks": {
    "dev": "deno run --watch main.ts"
  }
}
"#;

    // --- detect ---

    #[test]
    fn deno_detect_json() {
        assert!(DenoVersionFile.detect(DENO_JSON));
    }

    #[test]
    fn deno_detect_jsonc() {
        assert!(DenoVersionFile.detect(DENO_JSONC));
    }

    #[test]
    fn deno_detect_no_version() {
        assert!(!DenoVersionFile.detect(DENO_NO_VERSION));
    }

    // --- read_version ---

    #[test]
    fn deno_read_version_json() {
        assert_eq!(
            DenoVersionFile.read_version(DENO_JSON),
            Some("0.5.0".to_string()),
        );
    }

    #[test]
    fn deno_read_version_jsonc() {
        assert_eq!(
            DenoVersionFile.read_version(DENO_JSONC),
            Some("0.5.0".to_string()),
        );
    }

    #[test]
    fn deno_read_version_missing() {
        assert_eq!(DenoVersionFile.read_version(DENO_NO_VERSION), None);
    }

    // --- write_version ---

    #[test]
    fn deno_write_version_json() {
        let result = DenoVersionFile.write_version(DENO_JSON, "1.0.0").unwrap();
        assert!(result.contains(r#""version": "1.0.0""#));
        // Other content preserved.
        assert!(result.contains("tasks"));
    }

    #[test]
    fn deno_write_version_jsonc_preserves_comments() {
        let result = DenoVersionFile.write_version(DENO_JSONC, "1.0.0").unwrap();
        assert!(result.contains(r#""version": "1.0.0""#));
        assert!(result.contains("// The current release version."));
    }

    #[test]
    fn deno_write_version_no_field_returns_error() {
        let err = DenoVersionFile.write_version(DENO_NO_VERSION, "1.0.0");
        assert!(err.is_err());
    }

    // =======================================================================
    // Integration tests with tempdir
    // =======================================================================

    #[test]
    fn integration_update_package_json() {
        use crate::version_file::update_version_files;

        let dir = tempfile::tempdir().unwrap();
        let pkg = dir.path().join("package.json");
        std::fs::write(&pkg, PACKAGE_JSON).unwrap();

        let results = update_version_files(dir.path(), "3.0.0", &[]).unwrap();

        assert_eq!(results.len(), 1);
        assert_eq!(results[0].old_version, "1.2.3");
        assert_eq!(results[0].new_version, "3.0.0");
        assert_eq!(results[0].name, "package.json");

        let on_disk = std::fs::read_to_string(&pkg).unwrap();
        assert!(on_disk.contains(r#""version": "3.0.0""#));
    }

    #[test]
    fn integration_update_deno_json() {
        use crate::version_file::update_version_files;

        let dir = tempfile::tempdir().unwrap();
        let deno = dir.path().join("deno.json");
        std::fs::write(&deno, DENO_JSON).unwrap();

        let results = update_version_files(dir.path(), "1.0.0", &[]).unwrap();

        assert_eq!(results.len(), 1);
        assert_eq!(results[0].old_version, "0.5.0");
        assert_eq!(results[0].new_version, "1.0.0");
        assert_eq!(results[0].name, "deno.json");

        let on_disk = std::fs::read_to_string(&deno).unwrap();
        assert!(on_disk.contains(r#""version": "1.0.0""#));
    }

    #[test]
    fn integration_update_deno_jsonc() {
        use crate::version_file::update_version_files;

        let dir = tempfile::tempdir().unwrap();
        let deno = dir.path().join("deno.jsonc");
        std::fs::write(&deno, DENO_JSONC).unwrap();

        let results = update_version_files(dir.path(), "2.0.0", &[]).unwrap();

        assert_eq!(results.len(), 1);
        assert_eq!(results[0].old_version, "0.5.0");
        assert_eq!(results[0].new_version, "2.0.0");
        assert_eq!(results[0].name, "deno.json");

        let on_disk = std::fs::read_to_string(&deno).unwrap();
        assert!(on_disk.contains(r#""version": "2.0.0""#));
        assert!(on_disk.contains("// The current release version."));
    }
}
