#[path = "../support/mod.rs"]
mod support;

use std::path::Path;
use std::process::{Command, Output};
use support::TestRepo;

const RELEASE: &str = "--prerelease cannot be used with --release-as (for a prerelease of an exact version, give the full version, for example --release-as 2.0.0-rc.1)";
const FIRST: &str = "--prerelease cannot be used with --first-release";
const VALUES: [&str; 6] = ["2.0.0", "major", "minor", "patch", "2.0.0-rc.5", "banana"];
const TAGS: [&str; 2] = ["--prerelease", "--prerelease=beta"];

fn project(version: &str, tagged: bool, commit: &str) -> TestRepo {
    let mut repo = TestRepo::new().with_config("scheme = \"semver\"\n");
    repo.write("VERSION", &format!("{version}\n"));
    repo.git(&["add", "."]);
    repo.add_commit("chore: init");
    if tagged {
        repo.create_tag(&format!("v{version}"));
    }
    repo.add_commit(commit);
    repo
}

fn tagged() -> TestRepo {
    project("1.0.0", true, "feat: one")
}

#[track_caller]
fn bump(dir: &Path, args: &[&str], code: i32) -> Output {
    let output = Command::new(TestRepo::bin_path())
        .current_dir(dir)
        .env("LC_ALL", "C")
        .arg("bump")
        .args(args)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(code), "{args:?}: {output:?}");
    output
}

#[track_caller]
fn text(dir: &Path, args: &[&str], code: i32) -> String {
    let output = bump(dir, args, code);
    assert!(output.stdout.is_empty());
    String::from_utf8(output.stderr).unwrap()
}

#[track_caller]
fn json_error(dir: &Path, args: &[&str], message: &str) {
    let output = bump(dir, args, 2);
    assert!(output.stderr.is_empty());
    let error: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(error["status"], "error");
    assert_eq!(error["exit_code"], 2);
    assert_eq!(
        error["diagnostics"],
        serde_json::json!([{
            "code": "GITSTD-INVALID-ARGUMENT", "severity": "error", "message": message,
        }])
    );
}

#[test]
fn rejects_release_as() {
    let repo = tagged();
    for value in VALUES {
        for tag in TAGS {
            let error = text(repo.path(), &["--dry-run", "--release-as", value, tag], 2);
            assert_eq!(error, format!("error: {RELEASE}\n"));
        }
    }
}

#[test]
fn rejects_release_as_json() {
    let repo = tagged();
    for value in VALUES {
        for tag in TAGS {
            json_error(
                repo.path(),
                &["--dry-run", "--release-as", value, tag, "--format", "json"],
                RELEASE,
            );
        }
    }
}

#[test]
fn release_as_changes_nothing() {
    let repo = tagged();
    let before = repo.snapshot_state();
    let error = text(
        repo.path(),
        &["--release-as", "2.0.0", "--prerelease", "--yes"],
        2,
    );
    assert_eq!(error, format!("error: {RELEASE}\n"));
    assert_eq!(repo.snapshot_state(), before);
}

#[track_caller]
fn check_first(repo: TestRepo) {
    for tag in TAGS {
        let error = text(repo.path(), &["--dry-run", "--first-release", tag], 2);
        assert_eq!(error, format!("error: {FIRST}\n"));
    }
}

#[test]
fn rejects_first_without_tag() {
    check_first(project("1.0.0", false, "feat: one"));
}

#[test]
fn rejects_first_with_tag() {
    check_first(tagged());
}

#[test]
fn first_changes_nothing_json() {
    let repo = project("1.0.0", false, "feat: one");
    let before = repo.snapshot_state();
    json_error(
        repo.path(),
        &[
            "--first-release",
            "--prerelease",
            "--yes",
            "--format",
            "json",
        ],
        FIRST,
    );
    assert_eq!(repo.snapshot_state(), before);
}

#[test]
fn release_as_conflict_comes_first() {
    let error = text(
        tagged().path(),
        &[
            "--dry-run",
            "--first-release",
            "--prerelease",
            "--release-as",
            "2.0.0",
        ],
        2,
    );
    assert_eq!(error, format!("error: {RELEASE}\n"));
}

#[track_caller]
fn before_history(args: &[&str], message: &str) {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(text(dir.path(), args, 2), format!("error: {message}\n"));
    assert!(text(dir.path(), &["--dry-run", "--prerelease"], 2).contains("not a git repository"));
}

#[test]
fn release_as_precedes_history() {
    before_history(
        &["--dry-run", "--prerelease", "--release-as", "banana"],
        RELEASE,
    );
}

#[test]
fn first_precedes_history() {
    before_history(&["--dry-run", "--prerelease", "--first-release"], FIRST);
}

#[track_caller]
fn plan(repo: &TestRepo, args: &[&str], version: &str) -> String {
    let report = text(repo.path(), args, 0);
    assert!(report.contains(&format!("→ {version} (")), "{report}");
    report
}

#[test]
fn default_prerelease() {
    plan(&tagged(), &["--dry-run", "--prerelease"], "1.1.0-rc.0");
}

#[test]
fn named_prerelease() {
    plan(
        &tagged(),
        &["--dry-run", "--prerelease=beta"],
        "1.1.0-beta.0",
    );
}

#[test]
fn next_prerelease() {
    let repo = project("1.1.0-rc.0", true, "feat: one");
    plan(&repo, &["--dry-run", "--prerelease"], "1.1.0-rc.1");
}

#[test]
fn forced_prerelease() {
    let repo = project("1.0.0", true, "chore: one");
    plan(
        &repo,
        &["--dry-run", "--prerelease", "--force"],
        "1.0.1-rc.0",
    );
}

#[test]
fn skipped_prerelease() {
    let repo = project("1.0.0", true, "chore: one");
    let report = text(repo.path(), &["--dry-run", "--prerelease"], 0);
    assert!(report.contains("no bump-worthy commits found"));
}

#[test]
fn exact_release() {
    plan(&tagged(), &["--dry-run", "--release-as", "2.0.0"], "2.0.0");
}

#[test]
fn exact_prerelease() {
    plan(
        &tagged(),
        &["--dry-run", "--release-as", "2.0.0-rc.1"],
        "2.0.0-rc.1",
    );
}

#[test]
fn minor_release() {
    plan(&tagged(), &["--dry-run", "--release-as", "minor"], "1.1.0");
}

#[test]
fn invalid_version() {
    let error = text(tagged().path(), &["--dry-run", "--release-as", "banana"], 2);
    assert!(error.contains("invalid --release-as version 'banana'"));
}

#[test]
fn initial_release() {
    let repo = project("1.0.0", false, "feat: one");
    plan(&repo, &["--dry-run", "--first-release"], "1.0.0");
}

#[test]
fn initial_prerelease() {
    let repo = project("1.0.0-rc.1", false, "feat: one");
    plan(&repo, &["--dry-run", "--first-release"], "1.0.0-rc.1");
}

#[track_caller]
fn forced(value: &str, version: &str, reason: &str) {
    let report = plan(
        &tagged(),
        &["--dry-run", "--first-release", "--release-as", value],
        version,
    );
    assert!(report.contains(reason), "{report}");
    assert!(!report.contains("(first release)"));
}

#[test]
fn forced_version_reason() {
    forced("2.0.0", "2.0.0", "(forced as 2.0.0)");
}

#[test]
fn forced_level_reason() {
    forced("patch", "1.0.1", "(forced patch)");
}
