//! Project manifest version file engines.
//!
//! Supports `project.toml`, `project.json`, and `project.yaml` — the
//! driftsys project manifest format. Each file has a top-level `version`
//! field. No ecosystem tooling; always uses native string manipulation.

use crate::json::{jsonc_version, write_jsonc_version};
use crate::toml_helpers::{Value, find, replace};
use crate::version_file::{VersionFile, VersionFileError};

// ---------------------------------------------------------------------------
// project.toml
// ---------------------------------------------------------------------------

/// Version file engine for `project.toml`.
///
/// Uses only the top-level key `version`. Another value than a string, such as `1`,
/// counts too and becomes a string, but a table or an array does not count.
#[derive(Debug, Clone, Copy)]
pub struct ProjectTomlVersionFile;

impl VersionFile for ProjectTomlVersionFile {
    fn name(&self) -> &str {
        "project.toml"
    }

    fn filenames(&self) -> &[&str] {
        &["project.toml"]
    }

    fn detect(&self, content: &str) -> bool {
        self.read_version(content).is_some()
    }

    fn read_version(&self, content: &str) -> Option<String> {
        match find(content, &["version"])? {
            Value::String(version, _) => Some(version),
            Value::Other(place) => Some(content[place].to_string()),
            Value::Table | Value::Array => None,
        }
    }

    fn write_version(&self, content: &str, new_version: &str) -> Result<String, VersionFileError> {
        match find(content, &["version"]) {
            Some(Value::String(_, place)) => Ok(replace(content, place, new_version)),
            Some(Value::Other(place)) => Ok(replace(content, place, &format!("\"{new_version}\""))),
            Some(Value::Table | Value::Array) | None => Err(VersionFileError::NoVersionField),
        }
    }
}

// ---------------------------------------------------------------------------
// project.json
// ---------------------------------------------------------------------------

/// Version file engine for `project.json`.
///
/// Uses only the top-level field `version`, in strict JSON and in JSON with comments.
#[derive(Debug, Clone, Copy)]
pub struct ProjectJsonVersionFile;

impl VersionFile for ProjectJsonVersionFile {
    fn name(&self) -> &str {
        "project.json"
    }

    fn filenames(&self) -> &[&str] {
        &["project.json"]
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
// project.yaml
// ---------------------------------------------------------------------------

/// Version file engine for `project.yaml`.
///
/// Detects a top-level `version:` field (not indented).
#[derive(Debug, Clone, Copy)]
pub struct ProjectYamlVersionFile;

impl VersionFile for ProjectYamlVersionFile {
    fn name(&self) -> &str {
        "project.yaml"
    }

    fn filenames(&self) -> &[&str] {
        &["project.yaml"]
    }

    fn detect(&self, content: &str) -> bool {
        content
            .lines()
            .any(|line| line.starts_with("version:") && line.len() > "version:".len())
    }

    fn read_version(&self, content: &str) -> Option<String> {
        for line in content.lines() {
            if let Some(value) = line.strip_prefix("version:") {
                let value = value.trim().trim_matches('"').trim_matches('\'');
                if !value.is_empty() {
                    return Some(value.to_string());
                }
            }
        }
        None
    }

    fn write_version(&self, content: &str, new_version: &str) -> Result<String, VersionFileError> {
        let mut result = String::new();
        let mut replaced = false;

        for line in content.lines() {
            if !replaced && line.starts_with("version:") {
                result.push_str(&format!("version: \"{new_version}\""));
                result.push('\n');
                replaced = true;
                continue;
            }
            result.push_str(line);
            result.push('\n');
        }

        if !replaced {
            return Err(VersionFileError::NoVersionField);
        }
        if !content.ends_with('\n') && result.ends_with('\n') {
            result.pop();
        }
        Ok(result)
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    // === project.toml ===

    const TOML: &str = r#"name = "io.driftsys.myapp"
description = "My application"
version = "0.1.0"
license = "MIT"
"#;

    const TOML_NO_VERSION: &str = "name = \"io.driftsys.myapp\"\n";

    const TOML_VERSION_IN_SECTION: &str = r#"name = "io.driftsys.myapp"

[metadata]
version = "0.1.0"
"#;

    #[test]
    fn toml_detect() {
        assert!(ProjectTomlVersionFile.detect(TOML));
    }

    #[test]
    fn toml_detect_no_version() {
        assert!(!ProjectTomlVersionFile.detect(TOML_NO_VERSION));
    }

    #[test]
    fn toml_detect_ignores_section() {
        assert!(!ProjectTomlVersionFile.detect(TOML_VERSION_IN_SECTION));
    }

    #[test]
    fn toml_read() {
        assert_eq!(
            ProjectTomlVersionFile.read_version(TOML),
            Some("0.1.0".to_string()),
        );
    }

    #[test]
    fn toml_write() {
        let result = ProjectTomlVersionFile.write_version(TOML, "2.0.0").unwrap();
        assert!(result.contains("version = \"2.0.0\""));
        assert!(result.contains("license = \"MIT\""));
    }

    #[test]
    fn toml_write_no_version_errors() {
        assert!(
            ProjectTomlVersionFile
                .write_version(TOML_NO_VERSION, "1.0.0")
                .is_err()
        );
    }

    #[test]
    fn toml_array_is_not_a_version() {
        for content in ["[[version]]\nname = \"x\"\n", "version = [\"1.0.0\"]\n"] {
            assert_eq!(ProjectTomlVersionFile.read_version(content), None);
            assert!(!ProjectTomlVersionFile.detect(content));
            let written = ProjectTomlVersionFile.write_version(content, "2.0.0");
            assert!(written.is_err(), "{written:?}");
        }
    }

    // === project.json ===

    const JSON: &str = r#"{
  "name": "io.driftsys.myapp",
  "version": "0.1.0",
  "description": "My application"
}
"#;

    const JSON_NO_VERSION: &str = r#"{
  "name": "io.driftsys.myapp"
}
"#;

    #[test]
    fn json_detect() {
        assert!(ProjectJsonVersionFile.detect(JSON));
    }

    #[test]
    fn json_detect_no_version() {
        assert!(!ProjectJsonVersionFile.detect(JSON_NO_VERSION));
    }

    #[test]
    fn json_read() {
        assert_eq!(
            ProjectJsonVersionFile.read_version(JSON),
            Some("0.1.0".to_string()),
        );
    }

    #[test]
    fn json_write() {
        let result = ProjectJsonVersionFile.write_version(JSON, "2.0.0").unwrap();
        assert!(result.contains(r#""version": "2.0.0""#));
        assert!(result.contains(r#""name": "io.driftsys.myapp""#));
    }

    // === project.yaml ===

    const YAML: &str = "name: io.driftsys.myapp\nversion: \"0.1.0\"\nlicense: MIT\n";
    const YAML_UNQUOTED: &str = "name: io.driftsys.myapp\nversion: 0.1.0\nlicense: MIT\n";
    const YAML_NO_VERSION: &str = "name: io.driftsys.myapp\nlicense: MIT\n";

    #[test]
    fn yaml_detect() {
        assert!(ProjectYamlVersionFile.detect(YAML));
    }

    #[test]
    fn yaml_detect_unquoted() {
        assert!(ProjectYamlVersionFile.detect(YAML_UNQUOTED));
    }

    #[test]
    fn yaml_detect_no_version() {
        assert!(!ProjectYamlVersionFile.detect(YAML_NO_VERSION));
    }

    #[test]
    fn yaml_read_quoted() {
        assert_eq!(
            ProjectYamlVersionFile.read_version(YAML),
            Some("0.1.0".to_string()),
        );
    }

    #[test]
    fn yaml_read_unquoted() {
        assert_eq!(
            ProjectYamlVersionFile.read_version(YAML_UNQUOTED),
            Some("0.1.0".to_string()),
        );
    }

    #[test]
    fn yaml_write() {
        let result = ProjectYamlVersionFile.write_version(YAML, "2.0.0").unwrap();
        assert!(result.contains("version: \"2.0.0\""));
        assert!(result.contains("license: MIT"));
    }

    #[test]
    fn yaml_write_no_version_errors() {
        assert!(
            ProjectYamlVersionFile
                .write_version(YAML_NO_VERSION, "1.0.0")
                .is_err()
        );
    }
}
