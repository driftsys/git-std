#[path = "../support/mod.rs"]
mod support;

use snapbox::cmd::Command;
use support::TestRepo;

/// Basic version query returns the tag version.
#[test]
fn version_prints_current() {
    let mut repo = TestRepo::new();
    repo.add_commit("chore: init");
    repo.create_tag("v1.2.3");

    Command::new(TestRepo::bin_path())
        .args(["version"])
        .current_dir(repo.path())
        .assert()
        .success()
        .stdout_eq("1.2.3\n");
}

/// When no tags exist, `git std version` exits with a non-zero code.
#[test]
fn version_no_tag_exits_nonzero() {
    let mut repo = TestRepo::new();
    repo.add_commit("chore: init");

    Command::new(TestRepo::bin_path())
        .args(["version"])
        .current_dir(repo.path())
        .assert()
        .failure();
}

/// Before the first tag, a feature bumps the patch version from 0.0.0.
#[test]
fn version_next_and_label_without_a_tag() {
    let mut repo = TestRepo::new();
    repo.add_commit("feat: add a feature");

    for (query, expected) in [("--next", "0.0.1\n"), ("--label", "patch\n")] {
        Command::new(TestRepo::bin_path())
            .args(["version", query])
            .current_dir(repo.path())
            .assert()
            .success()
            .stdout_eq(expected);
    }
}

/// `--next` resolves the next semver given a feat commit since the tag.
#[test]
fn version_next_semver() {
    let mut repo = TestRepo::new();
    repo.add_commit("chore: init");
    repo.create_tag("v1.0.0");
    repo.add_commit("feat: add new feature");

    Command::new(TestRepo::bin_path())
        .args(["version", "--next"])
        .current_dir(repo.path())
        .assert()
        .success()
        .stdout_eq("1.1.0\n");
}

/// `--label` reports the bump level name (minor) for a feat commit.
#[test]
fn version_label_minor() {
    let mut repo = TestRepo::new();
    repo.add_commit("chore: init");
    repo.create_tag("v1.0.0");
    repo.add_commit("feat: add new feature");

    Command::new(TestRepo::bin_path())
        .args(["version", "--label"])
        .current_dir(repo.path())
        .assert()
        .success()
        .stdout_eq("minor\n");
}

/// `--code` returns the numeric version code for the current tag.
#[test]
fn version_code_semver() {
    let mut repo = TestRepo::new();
    repo.add_commit("chore: init");
    repo.create_tag("v1.2.3");

    Command::new(TestRepo::bin_path())
        .args(["version", "--code"])
        .current_dir(repo.path())
        .assert()
        .success()
        .stdout_eq("10020399\n");
}

/// `--format json` output contains the expected top-level fields.
#[test]
fn version_format_json_has_fields() {
    let mut repo = TestRepo::new();
    repo.add_commit("chore: init");
    repo.create_tag("v1.0.0");

    let output = Command::new(TestRepo::bin_path())
        .args(["version", "--format", "json"])
        .current_dir(repo.path())
        .output()
        .expect("failed to run git std version --format json");

    assert!(output.status.success(), "command should exit successfully");

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("\"version\""),
        "json output should contain 'version' field, got: {stdout}"
    );
    assert!(
        stdout.contains("\"code\""),
        "json output should contain 'code' field, got: {stdout}"
    );
    assert!(
        stdout.contains("\"next\""),
        "json output should contain 'next' field, got: {stdout}"
    );
}

/// `--describe` at an exact tag shows the version without a dev suffix.
#[test]
fn version_describe_at_tag() {
    let mut repo = TestRepo::new();
    repo.add_commit("chore: init");
    repo.create_tag("v1.0.0");

    let output = Command::new(TestRepo::bin_path())
        .args(["version", "--describe"])
        .current_dir(repo.path())
        .output()
        .expect("failed to run git std version --describe");

    assert!(output.status.success(), "command should exit successfully");

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("1.0.0"),
        "describe output should contain '1.0.0', got: {stdout}"
    );
    assert!(
        !stdout.contains("dev"),
        "describe output at exact tag should not contain 'dev', got: {stdout}"
    );
}

#[test]
fn help_explains_calver_and_shared_release_stops() {
    let output = Command::new(TestRepo::bin_path())
        .args(["version", "--help"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let help = String::from_utf8_lossy(&output.stdout);
    let help = help.split_whitespace().collect::<Vec<_>>().join(" ");
    let (next, label) = help.split_once(" --label ").unwrap();
    assert!(next.contains(r#"or from the date of today with `scheme = "calver"`."#));
    assert!(next.contains("in some states in which the bump stops"));
    assert!(label.contains("Stops where `--next` stops."));
}

const COLLISION: &str = "tag 'v1.0.1' already exists, so this version is already released \
    (to continue after it, commit this version in the version files first)";

fn conflicting_release() -> TestRepo {
    let mut repo = TestRepo::new();
    repo.add_commit("chore: init");
    repo.create_tag("v1.0.0");
    repo.git(&["checkout", "-qb", "other"]);
    repo.add_commit("fix: other");
    repo.create_tag("v1.0.1");
    repo.git(&["checkout", "-q", "-"]);
    repo.add_commit("fix: main");
    repo
}

#[test]
fn next_reports_existing_release_tag() {
    let repo = conflicting_release();
    Command::new(TestRepo::bin_path())
        .args(["version", "--next"])
        .current_dir(repo.path())
        .assert()
        .code(1)
        .stdout_eq("")
        .stderr_eq(format!("error: {COLLISION}\n"));
}

#[test]
fn json_warns_about_existing_release_tag() {
    let repo = conflicting_release();
    let output = Command::new(TestRepo::bin_path())
        .args(["version", "--format", "json"])
        .current_dir(repo.path())
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let doc: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    for field in ["next", "label"] {
        assert_eq!(doc.get(field), Some(&serde_json::Value::Null));
    }
    assert_eq!(
        doc["diagnostics"],
        serde_json::json!([{
            "code":"GITSTD-BUMP-PLAN", "severity":"warning", "message":COLLISION
        }])
    );
}

#[test]
fn next_refuses_empty_monorepo() {
    let mut repo = TestRepo::new().with_config("monorepo = true\n");
    repo.add_commit("fix: init");
    repo.create_tag("v1.0.0");
    Command::new(TestRepo::bin_path())
        .args(["version", "--next"])
        .current_dir(repo.path())
        .assert()
        .code(1)
        .stdout_eq("")
        .stderr_eq(
            "error: monorepo = true but no packages found \
            (configure [[packages]] or use a supported workspace layout)\n",
        );
}

#[test]
fn current_version_ignores_existing_release_tag() {
    let repo = conflicting_release();
    Command::new(TestRepo::bin_path())
        .arg("version")
        .current_dir(repo.path())
        .assert()
        .success()
        .stdout_eq("1.0.0\n")
        .stderr_eq("");
}
