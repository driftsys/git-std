//! #634, #641 — before the first commit, fix mode cannot save untracked or
//! intent-to-add files in a stash, so a fix-mode pre-commit hook warns when
//! such files exist and a fix-mode command runs.

use std::path::Path;
use std::process::Command as StdCommand;

use assert_cmd::Command;

const WARNING: &str = "warning: fix mode cannot back up untracked or intent-to-add files \
                       before the first commit; a command that changes one changes it \
                       permanently";

fn git(dir: &Path, args: &[&str]) {
    let output = StdCommand::new("git")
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
}

/// Create a repository without a commit, write the hook, and stage
/// `staged.txt` and the hook file.
fn init_unborn_repo(dir: &Path, hook_lines: &str) {
    git(dir, &["init"]);
    git(dir, &["config", "user.name", "Test"]);
    git(dir, &["config", "user.email", "test@test.com"]);
    std::fs::create_dir_all(dir.join(".githooks")).unwrap();
    std::fs::write(dir.join(".githooks/pre-commit.hooks"), hook_lines).unwrap();
    std::fs::write(dir.join("staged.txt"), "staged\n").unwrap();
    git(dir, &["add", "."]);
}

fn run_hook(dir: &Path, extra: &[&str]) -> std::process::Output {
    Command::cargo_bin("git-std")
        .unwrap()
        .args(["--color", "never", "hook", "run", "pre-commit"])
        .args(extra)
        .current_dir(dir)
        .output()
        .unwrap()
}

#[test]
fn untracked_file_before_first_commit_gives_warning() {
    let dir = tempfile::tempdir().unwrap();
    init_unborn_repo(dir.path(), "~ true\n");
    std::fs::write(dir.path().join("notes.txt"), "my notes\n").unwrap();

    let output = run_hook(dir.path(), &[]);

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "hook failed: {stderr}");
    assert_eq!(stderr.matches(WARNING).count(), 1, "{stderr}");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("notes.txt")).unwrap(),
        "my notes\n"
    );
}

/// The hook runs from a subdirectory with `GIT_LITERAL_PATHSPECS=1`, and the
/// untracked file is in the parent directory. The hook still finds it.
#[test]
fn untracked_file_outside_the_current_directory_gives_warning() {
    let dir = tempfile::tempdir().unwrap();
    init_unborn_repo(dir.path(), "~ true\n");
    std::fs::create_dir(dir.path().join("sub")).unwrap();
    std::fs::write(dir.path().join("sub/a.txt"), "a\n").unwrap();
    git(dir.path(), &["add", "sub/a.txt"]);
    std::fs::write(dir.path().join("notes.txt"), "my notes\n").unwrap();

    let output = Command::cargo_bin("git-std")
        .unwrap()
        .args(["--color", "never", "hook", "run", "pre-commit"])
        .env("GIT_LITERAL_PATHSPECS", "1")
        .current_dir(dir.path().join("sub"))
        .output()
        .unwrap();

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "hook failed: {stderr}");
    assert_eq!(stderr.matches(WARNING).count(), 1, "{stderr}");
}

#[test]
fn no_untracked_file_before_first_commit_gives_no_warning() {
    let dir = tempfile::tempdir().unwrap();
    init_unborn_repo(dir.path(), "~ true\n");

    let output = run_hook(dir.path(), &[]);

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "hook failed: {stderr}");
    assert!(!stderr.contains("warning"), "unexpected warning: {stderr}");
}

/// An ignored file gives no warning: the stash of fix mode leaves ignored
/// files out after the first commit too.
#[test]
fn ignored_file_before_first_commit_gives_no_warning() {
    let dir = tempfile::tempdir().unwrap();
    init_unborn_repo(dir.path(), "~ true\n");
    std::fs::write(dir.path().join(".gitignore"), "build.log\n").unwrap();
    git(dir.path(), &["add", ".gitignore"]);
    std::fs::write(dir.path().join("build.log"), "log\n").unwrap();

    let output = run_hook(dir.path(), &[]);

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "hook failed: {stderr}");
    assert!(!stderr.contains("warning"), "unexpected warning: {stderr}");
}

/// A check-mode command does not change files, so it gives no warning.
#[test]
fn check_mode_before_first_commit_gives_no_warning() {
    let dir = tempfile::tempdir().unwrap();
    init_unborn_repo(dir.path(), "! true\n");
    std::fs::write(dir.path().join("notes.txt"), "my notes\n").unwrap();

    let output = run_hook(dir.path(), &[]);

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "hook failed: {stderr}");
    assert!(!stderr.contains("warning"), "unexpected warning: {stderr}");
}

#[test]
fn json_output_before_first_commit_has_no_warning() {
    let dir = tempfile::tempdir().unwrap();
    init_unborn_repo(dir.path(), "~ true\n");
    std::fs::write(dir.path().join("notes.txt"), "my notes\n").unwrap();

    let output = run_hook(dir.path(), &["--format", "json"]);

    assert!(output.status.success());
    let _: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
}

/// A file added with `git add -N` has its content only in the work tree, and
/// the hook does not save it, so the hook warns.
#[test]
fn intent_to_add_file_before_first_commit_gives_warning() {
    let dir = tempfile::tempdir().unwrap();
    init_unborn_repo(dir.path(), "~ true\n");
    std::fs::write(dir.path().join("planned.txt"), "planned\n").unwrap();
    git(dir.path(), &["add", "-N", "planned.txt"]);

    let output = run_hook(dir.path(), &[]);

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "hook failed: {stderr}");
    assert_eq!(stderr.matches(WARNING).count(), 1, "{stderr}");
}

/// A fix-mode command whose glob matches no staged file does not run, so it
/// cannot change the untracked file and the hook gives no warning.
#[test]
fn fix_command_that_the_glob_skips_gives_no_warning() {
    let dir = tempfile::tempdir().unwrap();
    init_unborn_repo(dir.path(), "~ true *.rs\n");
    std::fs::write(dir.path().join("notes.txt"), "my notes\n").unwrap();

    let output = run_hook(dir.path(), &[]);

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "hook failed: {stderr}");
    assert!(!stderr.contains("warning"), "unexpected warning: {stderr}");
}

/// The same hook line warns when its glob matches a staged file.
#[test]
fn fix_command_that_the_glob_matches_gives_warning() {
    let dir = tempfile::tempdir().unwrap();
    init_unborn_repo(dir.path(), "~ true *.txt\n");
    std::fs::write(dir.path().join("notes.txt"), "my notes\n").unwrap();

    let output = run_hook(dir.path(), &[]);

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "hook failed: {stderr}");
    assert_eq!(stderr.matches(WARNING).count(), 1, "{stderr}");
}

/// Git pairs a file that is staged and then deleted with a similar
/// intent-to-add file as a rename, which hides the intent-to-add entry from a
/// diff that detects renames. The hook still warns.
#[test]
fn intent_to_add_file_that_looks_like_a_rename_gives_warning() {
    let dir = tempfile::tempdir().unwrap();
    init_unborn_repo(dir.path(), "~ true\n");
    let body = "line one\nline two\nline three\nline four\n";
    std::fs::write(dir.path().join("old.txt"), body).unwrap();
    git(dir.path(), &["add", "old.txt"]);
    std::fs::remove_file(dir.path().join("old.txt")).unwrap();
    std::fs::write(dir.path().join("new.txt"), body).unwrap();
    git(dir.path(), &["add", "-N", "new.txt"]);

    let output = run_hook(dir.path(), &[]);

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(stderr.matches(WARNING).count(), 1, "{stderr}");
}
