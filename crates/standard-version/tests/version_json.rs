//! Integration tests for JSON-format version file bumping:
//! package.json, deno.json, deno.jsonc.

use std::fs;

use standard_version::json::{PackageJsonError, is_valid_json, json_field_text};
use standard_version::{
    DenoVersionFile, JsonVersionFile, ProjectJsonVersionFile, VersionFile, update_version_files,
};

// =========================================================================
// package.json
// =========================================================================

#[test]
fn bump_cargo_and_package_json() {
    let dir = tempfile::tempdir().unwrap();

    fs::write(
        dir.path().join("Cargo.toml"),
        r#"[package]
name = "my-app"
version = "1.0.0"
edition = "2021"
"#,
    )
    .unwrap();

    fs::write(
        dir.path().join("package.json"),
        r#"{
  "name": "my-app",
  "version": "1.0.0",
  "main": "index.js"
}"#,
    )
    .unwrap();

    let results = update_version_files(dir.path(), "2.0.0", &[]).unwrap();

    assert_eq!(results.len(), 2);

    let cargo = results.iter().find(|r| r.name == "Cargo.toml").unwrap();
    assert_eq!(cargo.old_version, "1.0.0");
    assert_eq!(cargo.new_version, "2.0.0");

    let pkg = results.iter().find(|r| r.name == "package.json").unwrap();
    assert_eq!(pkg.old_version, "1.0.0");
    assert_eq!(pkg.new_version, "2.0.0");

    let cargo_disk = fs::read_to_string(dir.path().join("Cargo.toml")).unwrap();
    assert!(cargo_disk.contains(r#"version = "2.0.0""#));

    let pkg_disk = fs::read_to_string(dir.path().join("package.json")).unwrap();
    assert!(pkg_disk.contains(r#""version": "2.0.0""#));
}

// =========================================================================
// deno.json
// =========================================================================

#[test]
fn bump_deno_json() {
    let dir = tempfile::tempdir().unwrap();
    let deno = dir.path().join("deno.json");
    fs::write(
        &deno,
        r#"{
  "version": "1.0.0",
  "tasks": {
    "dev": "deno run --watch main.ts"
  }
}"#,
    )
    .unwrap();

    let results = update_version_files(dir.path(), "1.1.0", &[]).unwrap();

    assert_eq!(results.len(), 1);
    assert_eq!(results[0].name, "deno.json");
    assert_eq!(results[0].old_version, "1.0.0");
    assert_eq!(results[0].new_version, "1.1.0");

    let on_disk = fs::read_to_string(&deno).unwrap();
    assert!(on_disk.contains(r#""version": "1.1.0""#));
}

// =========================================================================
// deno.jsonc preserves comments
// =========================================================================

#[test]
fn bump_deno_jsonc_preserves_comments() {
    let dir = tempfile::tempdir().unwrap();
    let deno = dir.path().join("deno.jsonc");
    fs::write(
        &deno,
        r#"{
  // The current release version.
  "version": "1.0.0",
  "tasks": {
    "dev": "deno run --watch main.ts"
  }
}"#,
    )
    .unwrap();

    let results = update_version_files(dir.path(), "2.0.0", &[]).unwrap();

    assert_eq!(results.len(), 1);
    assert_eq!(results[0].name, "deno.json");
    assert_eq!(results[0].old_version, "1.0.0");
    assert_eq!(results[0].new_version, "2.0.0");

    let on_disk = fs::read_to_string(&deno).unwrap();
    assert!(on_disk.contains(r#""version": "2.0.0""#));
    assert!(
        on_disk.contains("// The current release version."),
        "JSONC comments should be preserved"
    );
}

// =========================================================================
// deno.json and project.json: only the top-level version
// =========================================================================

const JSONC_ENGINES: [&dyn VersionFile; 2] = [&DenoVersionFile, &ProjectJsonVersionFile];

#[test]
fn only_the_top_level_version_changes() {
    for other in [
        r#""tasks": {"version": "deno run v.ts"},"#,
        r#""imports": [{"version": "0.9.0"}],"#,
        r#"// "version": "0.9.0","#,
        r#"/* "version": "0.9.0", */"#,
        r#""note": "\"version\": \"0.9.0\"","#,
        r#""version": "0.9.0","#,
    ] {
        let content = format!("{{\n  {other}\n  \"version\" : \"1.0.0\", // own\n}}\n");
        for content in [
            content.replace('\n', "\r\n"),
            format!("\u{feff}{content}"),
            content,
        ] {
            for engine in JSONC_ENGINES {
                assert!(engine.detect(&content), "{content}");
                let version = engine.read_version(&content);
                assert_eq!(version.as_deref(), Some("1.0.0"), "{content}");
                let updated = engine.write_version(&content, "1.1.0").unwrap();
                assert_eq!(updated, content.replace("1.0.0", "1.1.0"));
            }
        }
    }
}

#[test]
fn a_file_without_a_top_level_version_has_none() {
    for content in [
        r#"{"tasks": {"version": "deno run v.ts"}}"#,
        r#"[{"version": "1.0.0"}]"#,
        r#"{"version": 1, "tasks": {"version": "1.0.0"}}"#,
        r#"{"version": ""}"#,
        "",
    ] {
        for engine in JSONC_ENGINES {
            assert!(!engine.detect(content), "{content}");
            assert_eq!(engine.read_version(content), None, "{content}");
            assert!(engine.write_version(content, "1.1.0").is_err(), "{content}");
        }
    }
}

/// Deno reads such files, and the version was always written.
#[test]
fn a_missing_comma_does_not_hide_the_version() {
    let content = "{\n  \"name\": \"x\"\n  \"version\": \"1.0.0\"\n}\n";
    for engine in JSONC_ENGINES {
        let updated = engine.write_version(content, "1.1.0").unwrap();
        assert_eq!(updated, content.replace("1.0.0", "1.1.0"));
    }
}

/// JavaScript accepts these values, so npm does too.
#[test]
fn json_with_an_unusual_value_or_mark_has_a_version() {
    let deep = format!("{}{}", "[".repeat(200), "]".repeat(200));
    for value in [r#""\ud800""#, "1e999", &deep, "1"] {
        for mark in ["", "\u{feff}"] {
            let content = format!(r#"{mark}{{"version": "0", "x": {value}, "version": "1.0.0"}}"#);
            assert_eq!(
                JsonVersionFile.read_version(&content).as_deref(),
                Some("1.0.0")
            );
            let expected = content.replace("1.0.0", "2.0.0");
            let written = JsonVersionFile.write_version(&content, "2.0.0");
            assert_eq!(written.unwrap(), expected);
        }
    }
}

/// npm accepts these names, and reads an escaped `version` as `version`.
#[test]
fn json_with_an_unusual_name_has_a_version() {
    for content in [
        r#"{"\ud800": 1, "version": "1.0.0"}"#,
        r#"{"\u0000": 1, "version": "1.0.0"}"#,
        r#"{"x": {"\ud800": {"version": "9.9.9"}}, "version": "1.0.0"}"#,
        r#"{"\u0076ersion": "1.0.0", "x": 1}"#,
        r#"{"version": "0.9.0", "v\u0065rsion" : "1.0.0"}"#,
    ] {
        assert!(is_valid_json(content), "{content}");
        let version = JsonVersionFile.read_version(content);
        assert_eq!(version.as_deref(), Some("1.0.0"), "{content}");
        let written = JsonVersionFile.write_version(content, "2.0.0");
        assert_eq!(written.unwrap(), content.replace("1.0.0", "2.0.0"));
    }
}

/// npm replaces such a version.
#[test]
fn json_replaces_each_version_that_is_a_string() {
    for old in ["", r"1.0.0\ud800", r#"\"1\""#] {
        let content = format!(r#"{{"version": "{old}"}}"#);
        assert!(JsonVersionFile.detect(&content), "{content}");
        let written = JsonVersionFile.write_version(&content, "2.0.0");
        assert_eq!(written.unwrap(), r#"{"version": "2.0.0"}"#);
    }
    for other in ["1", "null", "[49]", "{}"] {
        let content = format!(r#"{{"version": {other}}}"#);
        assert!(!JsonVersionFile.detect(&content), "{content}");
        assert!(JsonVersionFile.write_version(&content, "2.0.0").is_err());
    }
}

#[test]
fn json_validity_is_the_one_of_npm() {
    for content in ["{}", "\u{feff}{}", "[]", "null", "1e999"] {
        assert!(is_valid_json(content), "{content}");
    }
    for content in [
        "",
        "{",
        "{} {}",
        "{\"a\nb\": 1, \"version\": \"1.0.0\"}",
        r#"{"\x": 1, "version": "1.0.0"}"#,
        r#"{"\ud8": 1, "version": "1.0.0"}"#,
        r#"{"a": 01, "version": "1.0.0"}"#,
        r#"{a: 1, "version": "1.0.0"}"#,
    ] {
        assert!(!is_valid_json(content), "{content}");
        assert_eq!(JsonVersionFile.read_version(content), None, "{content}");
    }
}

/// The message names the first place that npm refuses.
#[test]
fn json_field_text_tells_why_there_is_no_field() {
    for (content, expected) in [
        (
            r#"{"version":"1.2.3",}"#,
            "trailing comma at line 1 column 20",
        ),
        (
            "\u{feff}{\"a\":{\"b\":1,}}",
            "trailing comma at line 1 column 13",
        ),
        (
            r#"{"x":1e999,"a":1,}"#,
            "trailing comma at line 1 column 18",
        ),
        ("", "EOF while parsing a value at line 1 column 0"),
    ] {
        match json_field_text(content, "version") {
            Err(PackageJsonError::InvalidJson(message)) => assert_eq!(message, expected),
            other => panic!("{content}: {other:?}"),
        }
    }
    for content in ["[]", "null", "1e999"] {
        let result = json_field_text(content, "version");
        assert!(matches!(result, Err(PackageJsonError::NotAnObject)));
    }
    assert!(matches!(json_field_text("{}", "version"), Ok(None)));
}
