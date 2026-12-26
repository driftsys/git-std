//! JSON version file engines for `package.json` and `deno.json`/`deno.jsonc`.
//!
//! Provides [`JsonVersionFile`] for npm/Node `package.json` files (parsed via
//! `serde_json`) and [`DenoVersionFile`] for Deno manifests (parsed via
//! `jsonc_parser` to support comments).

use std::ops::Range;
use std::sync::LazyLock;

use jsonc_parser::ast::Value;
use jsonc_parser::common::Ranged;
use jsonc_parser::errors::ParseError;

use crate::toml_helpers::replace;
use crate::version_file::{VersionFile, VersionFileError};

/// Regex pattern matching a JSON `"version"` field value.
///
/// Captures the version string in group 1.
const VERSION_PATTERN: &str = r#""version"\s*:\s*"([^"]+)""#;

/// Lazily compiled regex for `"version": "..."` fields in JSON files.
static VERSION_RE: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(VERSION_PATTERN).expect("valid regex"));

// ---------------------------------------------------------------------------
// JsonVersionFile (package.json)
// ---------------------------------------------------------------------------

/// Version file engine for `package.json`.
///
/// Uses `serde_json` for detection and reading, and a regex for
/// writing to preserve key order and formatting.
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
        let Ok(value) = serde_json::from_str::<serde_json::Value>(content) else {
            return false;
        };
        value.get("version").and_then(|v| v.as_str()).is_some()
    }

    fn read_version(&self, content: &str) -> Option<String> {
        let value: serde_json::Value = serde_json::from_str(content).ok()?;
        value
            .get("version")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
    }

    fn write_version(&self, content: &str, new_version: &str) -> Result<String, VersionFileError> {
        // Other objects can have a `version` too, such as `scripts`. Only the right one
        // changes what the file gives as its version.
        let replaced = |range: &std::ops::Range<usize>, version: &str| {
            format!(
                "{}{version}{}",
                &content[..range.start],
                &content[range.end..]
            )
        };
        let mut values = VERSION_RE
            .captures_iter(content)
            .filter_map(|captures| captures.get(1))
            .map(|value| value.range());
        let probe = "0.0.0-git-std-probe";
        values
            .find(|range| self.read_version(&replaced(range, probe)).as_deref() == Some(probe))
            .map(|range| replaced(&range, new_version))
            .ok_or(VersionFileError::NoVersionField)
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
fn parse_jsonc(content: &str) -> Result<Option<Value<'_>>, ParseError> {
    let text = without_mark(content);
    let parsed = jsonc_parser::parse_to_ast(text, &Default::default(), &Default::default());
    parsed.map(|parsed| parsed.value)
}

/// `content` without a byte order mark, which the parser does not accept.
fn without_mark(content: &str) -> &str {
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
