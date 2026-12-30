#[path = "../support/mod.rs"]
mod support;

use std::process::Command;
use support::TestRepo;

const EXACT: &str = "--release-as <version> is not supported with scheme = \"patch\"";
const LEVEL: &str = "patch-only scheme does not support --release-as minor or --release-as major";

fn project(version: &str) -> TestRepo {
    let mut repo = TestRepo::new().with_config("scheme = \"patch\"\n");
    repo.write("VERSION", version);
    repo.git(&["add", "."]);
    repo.add_commit("chore: init");
    repo
}

fn tagged() -> TestRepo {
    let mut repo = project("1.0.0\n");
    repo.create_tag("v1.0.0");
    repo.add_commit("fix: one");
    repo
}

#[track_caller]
fn bump(repo: &TestRepo, args: &[&str], code: i32) -> String {
    let output = Command::new(TestRepo::bin_path())
        .current_dir(repo.path())
        .arg("bump")
        .args(args)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(code), "{args:?}: {output:?}");
    assert!(output.stdout.is_empty());
    String::from_utf8(output.stderr).unwrap()
}

#[test]
fn rejects_non_levels() {
    let repo = tagged();
    for value in ["2.0.0", "1.0.7", "banana"] {
        let text = bump(&repo, &["--dry-run", "--release-as", value], 2);
        assert_eq!(text, format!("error: {EXACT}\n"));
    }
}

#[test]
fn exact_version_changes_nothing() {
    let repo = tagged();
    let before = repo.snapshot_state();
    let text = bump(&repo, &["--release-as", "2.0.0", "--yes"], 2);
    assert_eq!(text, format!("error: {EXACT}\n"));
    assert_eq!(repo.snapshot_state(), before);
}

#[test]
fn options_precede_breaking_changes() {
    let mut repo = tagged();
    repo.add_commit("feat!: remove API");
    for (value, message) in [("2.0.0", EXACT), ("minor", LEVEL), ("major", LEVEL)] {
        let text = bump(&repo, &["--dry-run", "--release-as", value], 2);
        assert_eq!(text, format!("error: {message}\n"));
    }
}

#[test]
fn prerelease_precedes_exact_version() {
    let text = bump(
        &tagged(),
        &["--dry-run", "--release-as", "2.0.0", "--prerelease"],
        2,
    );
    assert_eq!(
        text,
        "error: --prerelease is not supported with scheme = \"patch\"\n"
    );
}

#[test]
fn plans_next_patch() {
    let mut repo = tagged();
    for args in [
        &["--dry-run"][..],
        &["--dry-run", "--release-as", "patch"],
        &["--dry-run", "--release-as", "PATCH"],
    ] {
        assert!(bump(&repo, args, 0).contains("1.0.0 → 1.0.1"));
    }
    repo.add_commit("feat!: remove API");
    assert!(bump(&repo, &["--dry-run", "--force"], 0).contains("1.0.0 → 1.0.1"));
}

#[test]
fn first_release_checks_existing_tag() {
    let repo = tagged();
    let before = repo.snapshot_state();
    for args in [
        &["--first-release", "--dry-run"][..],
        &["--first-release", "--yes"],
    ] {
        let text = bump(&repo, args, 2);
        assert!(text.contains("tag 'v1.0.0' already exists"));
        assert_eq!(repo.snapshot_state(), before);
    }
}

#[test]
fn first_release_uses_the_tag_and_not_the_version_file() {
    let mut repo = project("3.0.0\n");
    repo.create_tag("v1.0.0");
    repo.add_commit("fix: one");
    let text = bump(&repo, &["--first-release", "--dry-run"], 2);
    assert!(text.contains("tag 'v1.0.0' already exists"), "{text}");
}

#[test]
fn breaking_change_precedes_tag_check() {
    let mut repo = tagged();
    repo.add_commit("feat!: remove API");
    let text = bump(&repo, &["--first-release"], 1);
    assert!(
        text.contains("breaking change not allowed on patch-only branch (use --force to override)")
    );
    let text = bump(&repo, &["--first-release", "--force"], 2);
    assert!(text.contains("tag 'v1.0.0' already exists"), "{text}");
}

#[test]
fn first_release_without_tag() {
    for (commit, args, tag) in [
        ("fix: one", &["--first-release"][..], "v3.0.0"),
        ("feat!: remove API", &["--first-release"], "v3.0.0"),
        (
            "fix: one",
            &["--first-release", "--release-as", "patch"],
            "v3.0.1",
        ),
    ] {
        let mut repo = project("3.0.0\n");
        repo.add_commit(commit);
        bump(&repo, args, 0);
        assert_eq!(repo.git(&["tag", "--points-at", "HEAD"]).trim(), tag);
    }
}

#[test]
fn first_release_rejects_exact_version() {
    let repo = project("3.0.0\n");
    let text = bump(
        &repo,
        &["--dry-run", "--first-release", "--release-as", "2.0.0"],
        2,
    );
    assert_eq!(text, format!("error: {EXACT}\n"));
}

#[test]
fn monorepo_keeps_package_rules() {
    let mut repo = TestRepo::new()
        .with_config("scheme = \"patch\"\nmonorepo = true\n[[packages]]\nname = 'a'\npath = 'a'\n");
    repo.write("a/file", "old");
    repo.git(&["add", "."]);
    repo.add_commit("chore: init");
    repo.create_tag("v1.0.0").create_tag("a@1.0.0");
    repo.write("a/file", "new");
    repo.git(&["add", "."]);
    repo.add_commit("fix: one");
    bump(&repo, &["--dry-run", "--release-as", "patch", "-p", "a"], 0);
    let text = bump(&repo, &["--dry-run", "--release-as", "2.0.0", "-p", "a"], 2);
    assert_eq!(
        text,
        "error: --release-as supports only patch, minor or major when monorepo = true\n"
    );
}

#[test]
fn exact_version_json_error() {
    let repo = tagged();
    let output = Command::new(TestRepo::bin_path())
        .current_dir(repo.path())
        .args([
            "bump",
            "--dry-run",
            "--release-as",
            "2.0.0",
            "--format",
            "json",
        ])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stderr.is_empty());
    let error: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(error["status"], "error");
    assert_eq!(error["exit_code"], 2);
    assert_eq!(
        error["diagnostics"],
        serde_json::json!([{
            "code": "GITSTD-INVALID-ARGUMENT", "severity": "error", "message": EXACT,
        }])
    );
}

#[test]
fn patch_options_precede_history() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(".git-std.toml"), "scheme = \"patch\"\n").unwrap();
    let run = |value: &str| {
        let output = Command::new(TestRepo::bin_path())
            .current_dir(dir.path())
            .env("LC_ALL", "C")
            .args(["bump", "--dry-run", "--release-as", value])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
        String::from_utf8(output.stderr).unwrap()
    };
    assert_eq!(run("2.0.0"), format!("error: {EXACT}\n"));
    assert!(run("patch").contains("not a git repository"));
}
