use std::path::Path;

use assert_cmd::Command;
use predicates::prelude::*;

/// Helper: run a git command and return stdout.
fn git(dir: &Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

/// Helper: initialise a git repo with a Cargo.toml and one commit.
fn init_bump_repo(dir: &Path) {
    git(dir, &["init"]);
    git(dir, &["config", "user.name", "Test"]);
    git(dir, &["config", "user.email", "test@test.com"]);

    // Write a minimal Cargo.toml.
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"test-pkg\"\nversion = \"0.0.0\"\nedition = \"2021\"\n",
    )
    .unwrap();

    git(dir, &["add", "Cargo.toml"]);
    git(dir, &["commit", "-m", "chore: init"]);
}

/// Helper: add a commit to a repo.
fn add_commit(dir: &Path, filename: &str, message: &str) {
    std::fs::write(dir.join(filename), message).unwrap();
    git(dir, &["add", filename]);
    git(dir, &["commit", "-m", message]);
}

/// Helper: create an annotated tag.
fn create_tag(dir: &Path, name: &str) {
    git(dir, &["tag", "-a", name, "-m", name]);
}

// --- Changelog --range integration tests ---

#[test]
fn changelog_range_valid_between_two_tags() {
    let dir = tempfile::tempdir().unwrap();
    init_bump_repo(dir.path());
    create_tag(dir.path(), "v1.0.0");

    add_commit(dir.path(), "a.txt", "feat: add feature A");
    add_commit(dir.path(), "b.txt", "fix: fix bug B");
    create_tag(dir.path(), "v1.1.0");

    let assert = Command::cargo_bin("git-std")
        .unwrap()
        .args(["changelog", "--range", "v1.0.0..v1.1.0"])
        .current_dir(dir.path())
        .assert()
        .success();

    let stdout = String::from_utf8_lossy(&assert.get_output().stdout);
    assert!(
        stdout.contains("add feature A"),
        "should contain the feat commit, got: {stdout}"
    );
    assert!(
        stdout.contains("fix bug B"),
        "should contain the fix commit, got: {stdout}"
    );
    assert!(
        stdout.contains("1.1.0"),
        "should use the 'to' tag as version label, got: {stdout}"
    );
}

#[test]
fn changelog_range_invalid_missing_dotdot() {
    let dir = tempfile::tempdir().unwrap();
    init_bump_repo(dir.path());

    Command::cargo_bin("git-std")
        .unwrap()
        .args(["changelog", "--range", "v1.0.0"])
        .current_dir(dir.path())
        .assert()
        .code(1)
        .stderr(predicate::str::contains("range must have the form A..B"));
}

#[test]
fn changelog_range_invalid_ref() {
    let dir = tempfile::tempdir().unwrap();
    init_bump_repo(dir.path());

    Command::cargo_bin("git-std")
        .unwrap()
        .args(["changelog", "--range", "nonexistent..also-nonexistent"])
        .current_dir(dir.path())
        .assert()
        .code(1)
        .stderr(predicate::str::contains("cannot resolve"));
}

#[test]
fn changelog_range_warns_on_reversed_range() {
    let dir = tempfile::tempdir().unwrap();
    init_bump_repo(dir.path());
    create_tag(dir.path(), "v1.0.0");

    add_commit(dir.path(), "a.txt", "feat: add feature A");
    create_tag(dir.path(), "v1.1.0");

    let assert = Command::cargo_bin("git-std")
        .unwrap()
        .args(["changelog", "--range", "v1.1.0..v1.0.0"])
        .current_dir(dir.path())
        .assert()
        .code(1);

    let stderr = String::from_utf8_lossy(&assert.get_output().stderr);
    assert!(
        stderr.contains("warning:") && stderr.contains("is empty"),
        "should print a warning about empty range, got stderr: {stderr}"
    );
    assert!(
        stderr.contains("hint:") && stderr.contains("did you mean 'v1.0.0..v1.1.0'"),
        "should print a hint with the corrected range, got stderr: {stderr}"
    );
}

#[test]
fn changelog_range_no_conventional_commits() {
    let dir = tempfile::tempdir().unwrap();
    init_bump_repo(dir.path());
    create_tag(dir.path(), "v1.0.0");

    // Add only non-conventional commits.
    add_commit(dir.path(), "a.txt", "random message with no type");

    let assert = Command::cargo_bin("git-std")
        .unwrap()
        .args(["changelog", "--range", "v1.0.0..HEAD"])
        .current_dir(dir.path())
        .assert()
        .success();

    let stderr = String::from_utf8_lossy(&assert.get_output().stderr);
    assert!(
        stderr.contains("no conventional commits found"),
        "should report no conventional commits, got stderr: {stderr}"
    );
}

#[test]
fn changelog_range_no_warning_for_same_commit_tags() {
    let dir = tempfile::tempdir().unwrap();
    init_bump_repo(dir.path());
    create_tag(dir.path(), "v1.0.0");

    // Create a second tag on the same commit.
    git(dir.path(), &["tag", "-a", "v1.0.1", "-m", "v1.0.1"]);

    let assert = Command::cargo_bin("git-std")
        .unwrap()
        .args(["changelog", "--range", "v1.0.0..v1.0.1"])
        .current_dir(dir.path())
        .assert()
        .success();

    let stderr = String::from_utf8_lossy(&assert.get_output().stderr);
    assert!(
        !stderr.contains("warning:"),
        "should not print a warning for same-commit tags, got stderr: {stderr}"
    );
    assert!(
        stderr.contains("no conventional commits found"),
        "should report no conventional commits, got stderr: {stderr}"
    );
}

// --- Changelog --full maintenance sections ---

#[test]
fn changelog_full_includes_maintenance_section_for_hidden_only_tag() {
    let dir = tempfile::tempdir().unwrap();
    init_bump_repo(dir.path());
    add_commit(dir.path(), "a.txt", "feat: add feature A");
    create_tag(dir.path(), "v1.0.0");
    add_commit(dir.path(), "b.txt", "chore: update deps");
    create_tag(dir.path(), "v1.0.1");

    Command::cargo_bin("git-std")
        .unwrap()
        .args(["changelog", "--full"])
        .current_dir(dir.path())
        .assert()
        .success()
        .stdout(predicate::str::contains("## 1.0.1"))
        .stdout(predicate::str::contains(
            "Maintenance release with no user-facing changes.",
        ))
        .stdout(predicate::str::contains("add feature A"));
}

#[test]
fn changelog_full_omits_unreleased_with_only_hidden_commits() {
    let dir = tempfile::tempdir().unwrap();
    init_bump_repo(dir.path());
    add_commit(dir.path(), "a.txt", "feat: add feature A");
    create_tag(dir.path(), "v1.0.0");
    add_commit(dir.path(), "b.txt", "chore: update deps");

    Command::cargo_bin("git-std")
        .unwrap()
        .args(["changelog", "--full"])
        .current_dir(dir.path())
        .assert()
        .success()
        .stdout(predicate::str::contains("## 1.0.0"))
        .stdout(predicate::str::contains("Unreleased").not())
        .stdout(predicate::str::contains("Maintenance release").not());
}

#[test]
fn changelog_incremental_writes_no_section_for_only_hidden_commits() {
    let dir = tempfile::tempdir().unwrap();
    init_bump_repo(dir.path());
    add_commit(dir.path(), "a.txt", "feat: add feature A");
    create_tag(dir.path(), "v1.0.0");
    add_commit(dir.path(), "b.txt", "chore: update deps");

    Command::cargo_bin("git-std")
        .unwrap()
        .args(["changelog", "--write"])
        .current_dir(dir.path())
        .assert()
        .success();

    assert!(
        !dir.path().join("CHANGELOG.md").exists(),
        "no CHANGELOG.md should be written for only hidden commits"
    );
}

#[test]
fn changelog_full_skips_extra_tags_on_a_release_commit() {
    let dir = tempfile::tempdir().unwrap();
    init_bump_repo(dir.path());
    add_commit(dir.path(), "a.txt", "feat: add feature A");
    create_tag(dir.path(), "v1.0.0");
    add_commit(dir.path(), "b.txt", "chore(release): 1.0.1");
    create_tag(dir.path(), "v1.0.1");
    create_tag(dir.path(), "core@1.0.1");
    create_tag(dir.path(), "latest");

    let assert = Command::cargo_bin("git-std")
        .unwrap()
        .args(["changelog", "--full"])
        .current_dir(dir.path())
        .assert()
        .success();

    let stdout = String::from_utf8_lossy(&assert.get_output().stdout);
    assert_eq!(stdout.matches("## 1.0.1").count(), 1, "got: {stdout}");
    assert!(!stdout.contains("core@"), "got: {stdout}");
    assert!(!stdout.contains("latest"), "got: {stdout}");
    assert!(stdout.contains("## 1.0.0"), "got: {stdout}");
}

#[test]
fn changelog_range_to_tag_with_only_hidden_commits_renders_maintenance() {
    let dir = tempfile::tempdir().unwrap();
    init_bump_repo(dir.path());
    create_tag(dir.path(), "v1.0.0");
    add_commit(dir.path(), "a.txt", "chore: update deps");
    create_tag(dir.path(), "v1.0.1");

    Command::cargo_bin("git-std")
        .unwrap()
        .args(["changelog", "--range", "v1.0.0..v1.0.1"])
        .current_dir(dir.path())
        .assert()
        .success()
        .stdout(predicate::str::contains("## 1.0.1"))
        .stdout(predicate::str::contains(
            "Maintenance release with no user-facing changes.",
        ));
}

#[test]
fn changelog_range_to_branch_with_only_hidden_commits_reports_nothing() {
    let dir = tempfile::tempdir().unwrap();
    init_bump_repo(dir.path());
    create_tag(dir.path(), "v1.0.0");
    add_commit(dir.path(), "a.txt", "chore: update deps");

    let assert = Command::cargo_bin("git-std")
        .unwrap()
        .args(["changelog", "--range", "v1.0.0..HEAD"])
        .current_dir(dir.path())
        .assert()
        .success()
        .stdout(predicate::str::contains("Maintenance release").not());

    let stderr = String::from_utf8_lossy(&assert.get_output().stderr);
    assert!(
        stderr.contains("no conventional commits found"),
        "got stderr: {stderr}"
    );
}

fn changelog_in(dir: &Path, args: &[&str]) -> String {
    let assert = Command::cargo_bin("git-std")
        .unwrap()
        .arg("changelog")
        .args(args)
        .current_dir(dir)
        .assert()
        .success();
    String::from_utf8_lossy(&assert.get_output().stdout).to_string()
}

#[test]
fn changelog_full_prefers_configured_tag_prefix_on_shared_commit() {
    let dir = tempfile::tempdir().unwrap();
    init_bump_repo(dir.path());
    std::fs::write(
        dir.path().join(".git-std.toml"),
        "[versioning]\ntag_prefix = \"app-\"\n",
    )
    .unwrap();
    add_commit(dir.path(), "a.txt", "feat: add feature A");
    create_tag(dir.path(), "app-1.0.0");
    add_commit(dir.path(), "b.txt", "fix: repair B");
    create_tag(dir.path(), "app-1.0.1");
    create_tag(dir.path(), "core@1.0.1");

    let stdout = changelog_in(dir.path(), &["--full"]);
    assert!(stdout.contains("## app-1.0.1"), "got: {stdout}");
    assert!(!stdout.contains("core@"), "got: {stdout}");
}

#[test]
fn changelog_range_accepts_full_tag_ref_as_end() {
    let dir = tempfile::tempdir().unwrap();
    init_bump_repo(dir.path());
    create_tag(dir.path(), "v1.0.0");
    add_commit(dir.path(), "a.txt", "chore: update deps");
    create_tag(dir.path(), "v1.0.1");

    let short = changelog_in(dir.path(), &["--range", "v1.0.0..v1.0.1"]);
    let full = changelog_in(dir.path(), &["--range", "v1.0.0..refs/tags/v1.0.1"]);
    assert_eq!(short, full);
    assert!(full.contains("## 1.0.1"), "got: {full}");
    assert!(full.contains("Maintenance release"), "got: {full}");
    assert!(!full.contains("refs/tags"), "got: {full}");
}

#[test]
fn changelog_range_to_tag_with_only_non_conventional_commits_matches_full() {
    let dir = tempfile::tempdir().unwrap();
    init_bump_repo(dir.path());
    create_tag(dir.path(), "v1.0.0");
    add_commit(dir.path(), "a.txt", "random message with no type");
    create_tag(dir.path(), "v1.0.1");

    let range = changelog_in(dir.path(), &["--range", "v1.0.0..v1.0.1"]);
    assert!(range.contains("## 1.0.1"), "got: {range}");
    assert!(range.contains("Maintenance release"), "got: {range}");
    let full = changelog_in(dir.path(), &["--full"]);
    assert!(
        full.contains(range.trim_end()),
        "range: {range}\nfull: {full}"
    );
}

#[test]
fn changelog_range_heading_links_compare_for_short_and_full_tag_refs() {
    let dir = tempfile::tempdir().unwrap();
    init_bump_repo(dir.path());
    git(
        dir.path(),
        &[
            "remote",
            "add",
            "origin",
            "https://github.com/acme/demo.git",
        ],
    );
    create_tag(dir.path(), "v1.0.0");
    add_commit(dir.path(), "a.txt", "feat: add feature A");
    create_tag(dir.path(), "v1.0.1");

    let link = "https://github.com/acme/demo/compare/v1.0.0...v1.0.1";
    let expected = changelog_in(dir.path(), &["--range", "v1.0.0..v1.0.1"]);
    assert!(expected.contains(link), "got: {expected}");
    for range in [
        "refs/tags/v1.0.0..refs/tags/v1.0.1",
        "refs/tags/v1.0.0..v1.0.1",
        "v1.0.0..refs/tags/v1.0.1",
    ] {
        let stdout = changelog_in(dir.path(), &["--range", range]);
        assert_eq!(stdout, expected, "range {range}");
    }
}

#[test]
fn changelog_range_start_as_full_tag_ref_links_compare_from_the_tag() {
    let dir = tempfile::tempdir().unwrap();
    init_bump_repo(dir.path());
    git(
        dir.path(),
        &[
            "remote",
            "add",
            "origin",
            "https://github.com/acme/demo.git",
        ],
    );
    create_tag(dir.path(), "v1.0.0");
    add_commit(dir.path(), "a.txt", "feat: add feature A");
    create_tag(dir.path(), "v1.1.0");

    let short = changelog_in(dir.path(), &["--range", "v1.0.0..HEAD"]);
    let full = changelog_in(dir.path(), &["--range", "refs/tags/v1.0.0..HEAD"]);
    assert!(full.contains("/compare/v1.0.0..."), "got: {full}");
    assert!(!full.contains("vrefs/tags"), "got: {full}");
    assert_eq!(short, full);
}

#[test]
fn changelog_full_prefers_prefixed_tag_when_it_is_seen_first() {
    let dir = tempfile::tempdir().unwrap();
    init_bump_repo(dir.path());
    std::fs::write(
        dir.path().join(".git-std.toml"),
        "[versioning]\ntag_prefix = \"zeta-\"\n",
    )
    .unwrap();
    add_commit(dir.path(), "a.txt", "feat: add feature A");
    create_tag(dir.path(), "zeta-1.0.0");
    add_commit(dir.path(), "b.txt", "fix: repair B");
    create_tag(dir.path(), "core@1.0.1");
    create_tag(dir.path(), "zeta-1.0.1");

    let stdout = changelog_in(dir.path(), &["--full"]);
    assert!(stdout.contains("## zeta-1.0.1"), "got: {stdout}");
    assert!(!stdout.contains("core@"), "got: {stdout}");
}
