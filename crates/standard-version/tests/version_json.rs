//! Integration tests for JSON-format version file bumping:
//! package.json, deno.json, deno.jsonc.

use std::fs;

use standard_version::{
    DenoVersionFile, ProjectJsonVersionFile, VersionFile, update_version_files,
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
