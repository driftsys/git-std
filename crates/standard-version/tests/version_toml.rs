//! Integration tests for TOML-format version file bumping: pyproject.toml, and
//! the forms of the version in all TOML files.

use std::fs;

use standard_version::{
    CargoVersionFile, ProjectTomlVersionFile, PyprojectVersionFile, VersionFile,
    update_version_files,
};

// =========================================================================
// pyproject.toml
// =========================================================================

#[test]
fn bump_pyproject_toml() {
    let dir = tempfile::tempdir().unwrap();
    let pyproject = dir.path().join("pyproject.toml");
    fs::write(
        &pyproject,
        r#"[project]
name = "my-app"
version = "1.0.0"
requires-python = ">=3.8"
"#,
    )
    .unwrap();

    let results = update_version_files(dir.path(), "1.2.0", &[]).unwrap();

    assert_eq!(results.len(), 1);
    assert_eq!(results[0].name, "pyproject.toml");
    assert_eq!(results[0].old_version, "1.0.0");
    assert_eq!(results[0].new_version, "1.2.0");

    let on_disk = fs::read_to_string(&pyproject).unwrap();
    assert!(on_disk.contains(r#"version = "1.2.0""#));
    assert!(on_disk.contains(r#"requires-python = ">=3.8""#));
}

// =========================================================================
// Each TOML form of the version
// =========================================================================

/// The version is 1.0.0, and only its text changes.
fn assert_only_the_version_changes(engine: &dyn VersionFile, content: &str) {
    assert!(engine.detect(content), "{content:?}");
    let version = engine.read_version(content);
    assert_eq!(version.as_deref(), Some("1.0.0"), "{content:?}");
    let updated = engine.write_version(content, "1.1.0").unwrap();
    assert_eq!(updated, content.replace("1.0.0", "1.1.0"), "{content:?}");
}

fn assert_no_version(engine: &dyn VersionFile, content: &str) {
    assert!(!engine.detect(content), "{content:?}");
    assert_eq!(engine.read_version(content), None, "{content:?}");
    let updated = engine.write_version(content, "1.1.0");
    assert!(updated.is_err(), "{content:?}: {updated:?}");
}

/// Forms of `version` in the table `{table}`, with the version 1.0.0.
const FORMS: [&str; 9] = [
    "[{table}] # c\nname = \"x\"\nversion = \"1.0.0\"\n",
    "[ {table} ]\nversion = \"1.0.0\"\n",
    "{table}.version = \"1.0.0\"\n",
    "{table} = { name = \"x\", version = \"1.0.0\" }\n",
    "[{table}]\nversion = \"1.0.0\" # keep # this\n",
    "[{table}]\r\nname = \"x\"\r\nversion = \"1.0.0\"\r\n",
    "[{table}]\nversion='1.0.0'",
    "[{table}]\n\"version\"   =   \"1.0.0\"\n",
    "\u{feff}[{table}]\nversion = \"1.0.0\"\n",
];

#[test]
fn each_form_of_the_version_in_a_table() {
    let cargo: (&dyn VersionFile, _) = (&CargoVersionFile, ["package", "workspace.package"]);
    let python: (&dyn VersionFile, _) = (&PyprojectVersionFile, ["project", "tool.poetry"]);
    for (engine, tables) in [cargo, python] {
        for table in tables {
            for form in FORMS {
                assert_only_the_version_changes(engine, &form.replace("{table}", table));
            }
        }
    }
}

#[test]
fn each_form_of_the_version_in_project_toml() {
    for content in [
        "version = \"1.0.0\" # keep\n",
        "name = \"x\"\r\nversion = \"1.0.0\"\r\n",
        "version='1.0.0'",
        "\"version\" = \"1.0.0\"\n",
        "\u{feff}version = \"1.0.0\"\n",
        "version-policy = \"strict\"\nversion = \"1.0.0\"\n",
        "versions = [\n  \"0.9.0\",\n]\nversion = \"1.0.0\"\n",
    ] {
        assert_only_the_version_changes(&ProjectTomlVersionFile, content);
    }
}

#[test]
fn another_key_is_not_the_version_of_project_toml() {
    for content in [
        "version-policy = \"strict\"\n",
        "version_file = \"x\"\n[metadata]\nversion = \"1.0.0\"\n",
        "version.policy = \"strict\"\n",
        "description = \"\"\"\nversion = 1.0.0\n\"\"\"\n",
    ] {
        assert_no_version(&ProjectTomlVersionFile, content);
    }
}

/// `project.toml` is the only file whose version did not have to be a string.
#[test]
fn a_version_that_is_not_a_string() {
    let content = "version = 1 # c\nname = \"x\"\n";
    let version = ProjectTomlVersionFile.read_version(content);
    assert_eq!(version.as_deref(), Some("1"));
    let updated = ProjectTomlVersionFile.write_version(content, "1.1.0");
    assert_eq!(updated.unwrap(), content.replace("1 #", "\"1.1.0\" #"));

    let shared = "[package]\nversion = 1\n[workspace.package]\nversion = \"1.0.0\"\n";
    assert_eq!(CargoVersionFile.read_version(shared), None);
    let poetry = "[project]\nversion = 1\n[tool.poetry]\nversion = \"1.0.0\"\n";
    assert_eq!(PyprojectVersionFile.read_version(poetry), None);
}

#[test]
fn an_inherited_version_is_not_the_version_of_the_crate() {
    for inherited in [
        "version.workspace = true",
        "version = { workspace = true }",
        "version = {workspace=true} # c",
    ] {
        let member = format!("[package]\nname = \"x\"\n{inherited}\n");
        assert_no_version(&CargoVersionFile, &member);
        let root = format!("{member}[workspace.package]\nversion = \"1.0.0\"\n");
        assert_only_the_version_changes(&CargoVersionFile, &root);
    }
}

#[test]
fn the_version_of_the_project_comes_before_the_one_of_poetry() {
    let poetry = "[tool.poetry]\nversion = \"0.9.0\"\n";
    for project in [
        "project.version = \"1.0.0\"\n",
        "[project] # x\nversion = \"1.0.0\"\n",
    ] {
        assert_only_the_version_changes(&PyprojectVersionFile, &format!("{project}{poetry}"));
    }
}

#[test]
fn a_file_that_is_not_valid_toml_has_no_version() {
    let broken = "version = \"1.0.0\"\nbroken =\n";
    assert_no_version(&CargoVersionFile, &format!("[package]\n{broken}"));
    assert_no_version(&PyprojectVersionFile, &format!("[project]\n{broken}"));
    assert_no_version(&ProjectTomlVersionFile, broken);
}
