// Tests for configuration error handling — now surfaced via `git std doctor`
// since the `config` subcommand was removed in #403.

use assert_cmd::Command;

fn git_std() -> Command {
    Command::cargo_bin("git-std").unwrap()
}

fn init_git_repo(dir: &std::path::Path) {
    std::process::Command::new("git")
        .current_dir(dir)
        .args(["init"])
        .status()
        .unwrap();
}

// ── Malformed TOML ───────────────────────────────────────────────────────────

#[test]
fn doctor_malformed_toml_shows_hint() {
    let dir = tempfile::tempdir().unwrap();
    init_git_repo(dir.path());
    std::fs::write(dir.path().join(".git-std.toml"), "[[broken toml = {\n").unwrap();

    let output = git_std()
        .args(["doctor"])
        .current_dir(dir.path())
        .assert()
        .code(1)
        .get_output()
        .clone();

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("hint:"),
        "should show a hint for invalid TOML, got: {stderr}"
    );
    assert!(
        stderr.contains(".git-std.toml invalid"),
        "hint should mention .git-std.toml, got: {stderr}"
    );
}

#[test]
fn doctor_malformed_toml_json_still_outputs_valid_json() {
    let dir = tempfile::tempdir().unwrap();
    init_git_repo(dir.path());
    std::fs::write(dir.path().join(".git-std.toml"), "broken [\n").unwrap();

    let output = git_std()
        .args(["doctor", "--format", "json"])
        .current_dir(dir.path())
        .assert()
        .code(1)
        .get_output()
        .clone();

    let stdout = String::from_utf8_lossy(&output.stdout);
    let parsed: serde_json::Value =
        serde_json::from_str(stdout.trim()).expect("should still output valid JSON");

    // Hints should list the error.
    let hints = parsed["hints"].as_array().expect("should have hints array");
    assert!(
        !hints.is_empty(),
        "should have at least one hint for malformed TOML"
    );

    // Configuration section should still be present with defaults.
    let config = parsed["sections"]["configuration"]
        .as_array()
        .expect("should have configuration section");
    let scheme = config
        .iter()
        .find(|r| r["key"] == "scheme")
        .expect("scheme should be present");
    assert_eq!(scheme["value"], "semver", "should fall back to default");
}

// ── Values that cannot be used ───────────────────────────────────────────────

/// The hints of `doctor --format json` and its configuration rows, for a
/// repository with this configuration.
fn doctor_json(config: &str) -> (Vec<String>, serde_json::Value) {
    let dir = tempfile::tempdir().unwrap();
    init_git_repo(dir.path());
    std::fs::write(dir.path().join(".git-std.toml"), config).unwrap();
    let output = git_std()
        .args(["doctor", "--format", "json"])
        .current_dir(dir.path())
        .assert()
        .code(1)
        .get_output()
        .clone();
    let parsed: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(parsed["status"], "fail", "{parsed}");
    let hints = parsed["hints"].as_array().unwrap();
    let hints = hints.iter().map(|h| h.as_str().unwrap().to_owned());
    (hints.collect(), parsed["sections"]["configuration"].clone())
}

/// The row of `key` shows `value` as a default, not as a value of the file.
fn assert_default(rows: &serde_json::Value, key: &str, value: &str) {
    let rows = rows.as_array().unwrap();
    let row = rows.iter().find(|r| r["key"] == key).unwrap();
    assert_eq!(row["value"], value, "{row}");
    assert_eq!(row["source"], "default", "{row}");
}

#[test]
fn doctor_reports_a_scheme_of_the_wrong_type_and_shows_the_default() {
    // scheme expects a string; provide an integer.
    let (hints, rows) = doctor_json("scheme = 123\n");
    let expected = ".git-std.toml invalid: scheme must be ";
    assert!(hints.iter().any(|h| h.starts_with(expected)), "{hints:?}");
    assert_default(&rows, "scheme", "semver");
}

#[test]
fn doctor_reports_a_strict_of_the_wrong_type_and_shows_the_default() {
    // strict expects a boolean; provide a string.
    let (hints, rows) = doctor_json("strict = \"yes\"\n");
    let expected = ".git-std.toml invalid: strict must be a boolean";
    assert!(hints.iter().any(|h| h.starts_with(expected)), "{hints:?}");
    assert_default(&rows, "strict", "false");
}

#[test]
fn doctor_names_every_problem_of_a_file_that_cannot_be_used() {
    let (hints, rows) = doctor_json("strict = \"yes\"\ntag_prefx = \"rel-\"\ntypes = [\"a\"]\n");
    let hint = hints.iter().find(|h| h.contains("strict")).unwrap();
    assert!(hint.contains("unknown key tag_prefx"), "{hint}");
    assert_default(&rows, "types", "[11]");
}

// ── Invalid calver_format ────────────────────────────────────────────────────

#[test]
fn doctor_reports_an_invalid_calver_format_and_shows_the_defaults() {
    let config = "scheme = \"calver\"\n\n[versioning]\ncalver_format = \"INVALID\"\n";
    let (hints, rows) = doctor_json(config);
    let expected = ".git-std.toml invalid: versioning.calver_format ";
    assert!(hints.iter().any(|h| h.starts_with(expected)), "{hints:?}");
    assert_default(&rows, "scheme", "semver");
    assert_default(&rows, "calver_format", "YYYY.MM.PATCH");
}
