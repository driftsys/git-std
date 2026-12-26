//! pyproject.toml version file engine.
//!
//! Implements [`VersionFile`] for Python's `pyproject.toml` manifest, detecting
//! and rewriting the `version` field inside the `[project]` table, or inside
//! `[tool.poetry]` if `[project]` has none. All other text stays as it is.

use crate::toml_helpers::{find, read_string, write_string};
use crate::version_file::{VersionFile, VersionFileError};

const PROJECT_VERSION: [&str; 2] = ["project", "version"];
const POETRY_VERSION: [&str; 3] = ["tool", "poetry", "version"];

/// The keys of the version that a bump replaces.
fn version_keys(content: &str) -> &'static [&'static str] {
    match find(content, &PROJECT_VERSION) {
        None => &POETRY_VERSION,
        Some(_) => &PROJECT_VERSION,
    }
}

/// Version file engine for `pyproject.toml`.
#[derive(Debug, Clone, Copy)]
pub struct PyprojectVersionFile;

impl VersionFile for PyprojectVersionFile {
    fn name(&self) -> &str {
        "pyproject.toml"
    }

    fn filenames(&self) -> &[&str] {
        &["pyproject.toml"]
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

    const BASIC_PYPROJECT: &str = r#"[project]
name = "my-package"
version = "0.1.0"
description = "A test package"
"#;

    const MULTI_SECTION_PYPROJECT: &str = r#"[project]
name = "my-package"
version = "0.1.0"
description = "A test package"

[tool.poetry]
version = "0.1.0"
"#;

    // --- detect ---

    #[test]
    fn detect_with_project_version() {
        assert!(PyprojectVersionFile.detect(BASIC_PYPROJECT));
    }

    #[test]
    fn detect_without_project_section() {
        let content = "[tool.poetry]\nversion = \"1.0.0\"\n";
        assert!(PyprojectVersionFile.detect(content));
    }

    #[test]
    fn detect_without_version() {
        let content = "[project]\nname = \"x\"\n\n[tool.other]\nversion = \"1.0.0\"\n";
        assert!(!PyprojectVersionFile.detect(content));
    }

    #[test]
    fn detect_project_without_version() {
        let content = "[project]\nname = \"x\"\n\n[tool.poetry]\nversion = \"1.0.0\"\n";
        assert!(PyprojectVersionFile.detect(content));
    }

    // --- read_version ---

    #[test]
    fn read_version_basic() {
        assert_eq!(
            PyprojectVersionFile.read_version(BASIC_PYPROJECT),
            Some("0.1.0".to_string()),
        );
    }

    #[test]
    fn read_version_no_project() {
        let content = "[tool.poetry]\nversion = \"1.0.0\"\n";
        assert_eq!(
            PyprojectVersionFile.read_version(content),
            Some("1.0.0".to_string()),
        );
    }

    #[test]
    fn read_version_prefers_project() {
        let content = "[tool.poetry]\nversion = \"2.0.0\"\n\n[project]\nversion = \"1.0.0\"\n";
        assert_eq!(
            PyprojectVersionFile.read_version(content),
            Some("1.0.0".to_string()),
        );
    }

    // --- write_version ---

    #[test]
    fn write_version_basic() {
        let result = PyprojectVersionFile
            .write_version(BASIC_PYPROJECT, "1.0.0")
            .unwrap();
        assert!(result.contains("version = \"1.0.0\""));
        assert!(result.contains("name = \"my-package\""));
        assert!(result.contains("description = \"A test package\""));
    }

    #[test]
    fn write_version_only_in_project_section() {
        let result = PyprojectVersionFile
            .write_version(MULTI_SECTION_PYPROJECT, "2.0.0")
            .unwrap();
        assert!(result.contains("version = \"2.0.0\""));
        // [tool.poetry] version untouched — count occurrences.
        let count = result.matches("version = \"0.1.0\"").count();
        assert_eq!(count, 1, "tool.poetry version should remain 0.1.0");
    }

    #[test]
    fn write_version_prefers_project() {
        let content = "[tool.poetry]\nversion = \"2.0.0\"\n\n[project]\nversion = \"1.0.0\"\n";
        let result = PyprojectVersionFile.write_version(content, "1.1.0");
        assert_eq!(result.unwrap(), content.replace("1.0.0", "1.1.0"));
    }

    #[test]
    fn write_version_in_poetry_section() {
        let content = "[project]\nname = \"x\"\n\n[tool.poetry]\nversion = \"1.0.0\"\n";
        let result = PyprojectVersionFile.write_version(content, "2.0.0");
        assert_eq!(result.unwrap(), content.replace("1.0.0", "2.0.0"));
    }

    #[test]
    fn write_version_no_field_returns_error() {
        let content = "[project]\nname = \"x\"\n";
        let err = PyprojectVersionFile.write_version(content, "1.0.0");
        assert!(err.is_err());
    }

    #[test]
    fn write_version_preserves_no_trailing_newline() {
        let content = "[project]\nname = \"x\"\nversion = \"0.1.0\"";
        let result = PyprojectVersionFile
            .write_version(content, "0.2.0")
            .unwrap();
        assert!(!result.ends_with('\n'));
        assert!(result.contains("version = \"0.2.0\""));
    }

    #[test]
    fn integration_with_tempdir() {
        use std::fs;

        let dir = tempfile::tempdir().unwrap();
        let pyproject = dir.path().join("pyproject.toml");
        fs::write(
            &pyproject,
            r#"[project]
name = "example"
version = "0.1.0"
requires-python = ">=3.8"

[tool.setuptools]
packages = ["example"]
"#,
        )
        .unwrap();

        let content = fs::read_to_string(&pyproject).unwrap();
        assert!(PyprojectVersionFile.detect(&content));
        assert_eq!(
            PyprojectVersionFile.read_version(&content),
            Some("0.1.0".to_string()),
        );

        let updated = PyprojectVersionFile
            .write_version(&content, "2.0.0")
            .unwrap();
        fs::write(&pyproject, &updated).unwrap();

        let on_disk = fs::read_to_string(&pyproject).unwrap();
        assert!(on_disk.contains("version = \"2.0.0\""));
        assert!(on_disk.contains("name = \"example\""));
        assert!(on_disk.contains("requires-python = \">=3.8\""));
    }
}
