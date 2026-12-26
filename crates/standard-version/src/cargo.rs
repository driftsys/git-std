//! Cargo.toml version file engine.
//!
//! Implements [`VersionFile`] for Rust's `Cargo.toml` manifest, detecting and
//! rewriting the `version` field inside the `[package]` table (regular crate)
//! or the `[workspace.package]` table (workspace manifest). All other text stays
//! as it is.

use crate::toml_helpers::{Value, find, read_string, write_string};
use crate::version_file::{VersionFile, VersionFileError};

const PACKAGE_VERSION: [&str; 2] = ["package", "version"];
const SHARED_VERSION: [&str; 3] = ["workspace", "package", "version"];

/// Write `new_version` in place of the string `[package].version`, in any TOML
/// form: under a header, as a dotted key or in an inline table. All other text,
/// also comments and quotes, stays as it is.
///
/// # Errors
///
/// Returns [`VersionFileError::NoVersionField`] if `content` is not valid TOML,
/// or has no such string.
///
/// # Examples
///
/// ```
/// use standard_version::cargo::write_package_version;
///
/// let manifest = "package.version = '1.0.0' # own\n";
/// let updated = write_package_version(manifest, "1.1.0")?;
/// assert_eq!(updated, "package.version = '1.1.0' # own\n");
/// # Ok::<(), standard_version::VersionFileError>(())
/// ```
pub fn write_package_version(content: &str, new_version: &str) -> Result<String, VersionFileError> {
    write_string(content, &PACKAGE_VERSION, new_version)
}

/// Like [`write_package_version`], for `[workspace.package].version`.
/// Returns the errors of [`write_package_version`].
pub fn write_workspace_package_version(
    content: &str,
    new_version: &str,
) -> Result<String, VersionFileError> {
    write_string(content, &SHARED_VERSION, new_version)
}

/// Version file engine for `Cargo.toml`.
///
/// Handles both regular crates (`[package]`) and workspace manifests
/// (`[workspace.package]`), trying `[package]` first.
#[derive(Debug, Clone, Copy)]
pub struct CargoVersionFile;

/// The keys of the version that a bump replaces. The one of `[package]` counts, unless
/// there is none or it is a table, such as `version = { workspace = true }`.
fn version_keys(content: &str) -> &'static [&'static str] {
    match find(content, &PACKAGE_VERSION) {
        None | Some(Value::Table) => &SHARED_VERSION,
        Some(_) => &PACKAGE_VERSION,
    }
}

impl VersionFile for CargoVersionFile {
    fn name(&self) -> &str {
        "Cargo.toml"
    }

    fn filenames(&self) -> &[&str] {
        &["Cargo.toml"]
    }

    fn detect(&self, content: &str) -> bool {
        self.read_version(content).is_some()
    }

    fn read_version(&self, content: &str) -> Option<String> {
        read_string(content, version_keys(content))
    }

    fn write_version(&self, content: &str, new_version: &str) -> Result<String, VersionFileError> {
        write_string(content, version_keys(content), new_version)
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    const BASIC_TOML: &str = r#"[package]
name = "my-crate"
version = "0.1.0"
edition = "2021"
"#;

    const MULTI_SECTION_TOML: &str = r#"[package]
name = "my-crate"
version = "0.1.0"

[dependencies]
foo = { version = "1.0" }
"#;

    // --- detect ---

    #[test]
    fn detect_with_package_version() {
        assert!(CargoVersionFile.detect(BASIC_TOML));
    }

    #[test]
    fn detect_without_package_section() {
        let content = "[dependencies]\nfoo = \"1\"\n";
        assert!(!CargoVersionFile.detect(content));
    }

    #[test]
    fn detect_version_only_in_deps() {
        let content = "[package]\nname = \"x\"\n\n[dependencies]\nfoo = { version = \"1\" }\n";
        assert!(!CargoVersionFile.detect(content));
    }

    // --- read_version ---

    #[test]
    fn read_version_basic() {
        assert_eq!(
            CargoVersionFile.read_version(BASIC_TOML),
            Some("0.1.0".to_string()),
        );
    }

    #[test]
    fn read_version_no_package() {
        let content = "[dependencies]\nfoo = \"1\"\n";
        assert_eq!(CargoVersionFile.read_version(content), None);
    }

    // --- write_version ---

    #[test]
    fn write_version_basic() {
        let result = CargoVersionFile.write_version(BASIC_TOML, "1.0.0").unwrap();
        assert!(result.contains("version = \"1.0.0\""));
        assert!(result.contains("name = \"my-crate\""));
        assert!(result.contains("edition = \"2021\""));
    }

    #[test]
    fn write_version_only_in_package_section() {
        let result = CargoVersionFile
            .write_version(MULTI_SECTION_TOML, "2.0.0")
            .unwrap();
        assert!(result.contains("version = \"2.0.0\""));
        // Dependency version untouched.
        assert!(result.contains("foo = { version = \"1.0\" }"));
    }

    #[test]
    fn write_version_no_field_returns_error() {
        let content = "[package]\nname = \"x\"\n";
        let err = CargoVersionFile.write_version(content, "1.0.0");
        assert!(err.is_err());
    }

    #[test]
    fn write_version_preserves_no_trailing_newline() {
        let content = "[package]\nname = \"x\"\nversion = \"0.1.0\"";
        let result = CargoVersionFile.write_version(content, "0.2.0").unwrap();
        assert!(!result.ends_with('\n'));
        assert!(result.contains("version = \"0.2.0\""));
    }

    // --- workspace.package ---

    const WORKSPACE_TOML: &str = r#"[workspace]
members = ["app"]
resolver = "2"

[workspace.package]
version = "0.10.0"
edition = "2021"

[workspace.dependencies]
anyhow = "1"
"#;

    #[test]
    fn detect_workspace_package_version() {
        assert!(CargoVersionFile.detect(WORKSPACE_TOML));
    }

    #[test]
    fn read_version_workspace_package() {
        assert_eq!(
            CargoVersionFile.read_version(WORKSPACE_TOML),
            Some("0.10.0".to_string()),
        );
    }

    #[test]
    fn write_version_workspace_package() {
        let result = CargoVersionFile
            .write_version(WORKSPACE_TOML, "0.11.0")
            .unwrap();
        assert!(result.contains("version = \"0.11.0\""));
        // [workspace.dependencies] versions untouched.
        assert!(result.contains("anyhow = \"1\""));
        // members and resolver untouched.
        assert!(result.contains("members = [\"app\"]"));
    }

    #[test]
    fn package_section_takes_priority_over_workspace_package() {
        // A crate Cargo.toml that happens to also mention [workspace.package]
        // should use [package] version, not [workspace.package].
        let content = "[package]\nname = \"x\"\nversion = \"1.0.0\"\n\n[workspace.package]\nversion = \"2.0.0\"\n";
        assert_eq!(
            CargoVersionFile.read_version(content),
            Some("1.0.0".to_string()),
        );
    }

    // --- writes by key ---

    #[test]
    fn writes_each_form_of_the_shared_version() {
        for content in [
            "[workspace.package] # shared\nversion = '1.0.0' # keep\n",
            "[workspace]\npackage = { version = \"1.0.0\" }\n",
            "[workspace]\npackage.version = \"1.0.0\"\r\n",
            "workspace.package.version = \"\"\"1.0.0\"\"\"",
            "workspace.package.version = '''1.0.0'''",
            "\u{feff}[workspace.package]\nversion = \"1.0.0\"\n",
        ] {
            let updated = write_workspace_package_version(content, "1.1.0").unwrap();
            assert_eq!(updated, content.replace("1.0.0", "1.1.0"), "{content:?}");
        }
    }

    #[test]
    fn writes_only_the_version_of_the_named_table() {
        let content = "[package]\nversion = \"1.0.0\"\n[workspace.package]\nversion = \"1.0.0\"\n";
        assert_eq!(
            write_package_version(content, "2.0.0").unwrap(),
            content.replacen("1.0.0", "2.0.0", 1),
        );
    }

    #[test]
    fn a_version_that_is_no_string_is_not_written() {
        for content in [
            "[package]\nversion.workspace = true\n",
            "[package]\nversion = 1\n",
            "[package]\nname = \"a\"\n",
            "[package\nversion = \"1.0.0\"\n",
        ] {
            assert!(
                write_package_version(content, "1.1.0").is_err(),
                "{content:?}"
            );
        }
    }
}
