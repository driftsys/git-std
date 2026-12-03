//! #633 — a fix-mode pre-commit hook keeps a staged type change, such as a
//! regular file replaced by a symbolic link.
//!
//! `git stash push` writes the committed file back to the path, and
//! `git stash apply` restores the new type in the work tree only. Each test
//! stages a type change, runs a pre-commit hook, and checks that the type
//! change stays staged and that the stash list is empty.
#![cfg(unix)]

use std::os::unix::fs::symlink;
use std::path::Path;
use std::process::Command as StdCommand;

use assert_cmd::Command;

fn git(dir: &Path, args: &[&str]) -> String {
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
    String::from_utf8_lossy(&output.stdout)
        .trim_end_matches('\n')
        .to_string()
}

/// Commit `notes.txt`, `link.txt` (a symbolic link to `notes.txt`) and
/// `other.txt`, and write the hook.
fn init_repo(dir: &Path, hook_lines: &str) {
    git(dir, &["init"]);
    git(dir, &["config", "user.name", "Test"]);
    git(dir, &["config", "user.email", "test@test.com"]);
    std::fs::write(dir.join("notes.txt"), "notes committed\n").unwrap();
    std::fs::write(dir.join("other.txt"), "other committed\n").unwrap();
    symlink("notes.txt", dir.join("link.txt")).unwrap();
    git(dir, &["add", "."]);
    git(dir, &["commit", "-m", "initial"]);
    std::fs::create_dir_all(dir.join(".githooks")).unwrap();
    std::fs::write(dir.join(".githooks/pre-commit.hooks"), hook_lines).unwrap();
}

/// Replace the regular file `notes.txt` with a symbolic link to `target` and
/// stage the change.
fn stage_file_to_link(dir: &Path, target: &str) {
    std::fs::remove_file(dir.join("notes.txt")).unwrap();
    symlink(target, dir.join("notes.txt")).unwrap();
    git(dir, &["add", "--", "notes.txt"]);
}

/// Run the hook in `dir` and return whether it succeeded and its standard
/// error.
fn run_hook(dir: &Path) -> (bool, String) {
    let output = Command::cargo_bin("git-std")
        .unwrap()
        .args(["--color", "never", "hook", "run", "pre-commit"])
        .current_dir(dir)
        .output()
        .unwrap();
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

fn run_hook_ok(dir: &Path) -> String {
    let (is_success, stderr) = run_hook(dir);
    assert!(is_success, "hook failed: {stderr}");
    stderr
}

fn staged_status(dir: &Path) -> String {
    git(dir, &["diff", "--cached", "--name-status", "--no-renames"])
}

/// The mode of `path` in the index.
fn index_mode(dir: &Path, path: &str) -> String {
    let entry = git(dir, &["ls-files", "--stage", "--", path]);
    entry.split(' ').next().unwrap_or_default().to_string()
}

fn assert_clean_stash(dir: &Path, stderr: &str) {
    assert_eq!(git(dir, &["stash", "list"]), "", "stash left: {stderr}");
    let backup = StdCommand::new("git")
        .current_dir(dir)
        .args(["rev-parse", "--verify", "--quiet", "refs/git-std/backup"])
        .output()
        .unwrap();
    assert!(!backup.status.success(), "unexpected backup: {stderr}");
}

/// A regular file replaced by a symbolic link stays staged as a symbolic link.
#[test]
fn file_replaced_by_link_stays_staged() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ true\n");
    stage_file_to_link(dir.path(), "other.txt");

    let stderr = run_hook_ok(dir.path());

    assert!(!stderr.contains("warning"), "unexpected warning: {stderr}");
    assert_eq!(staged_status(dir.path()), "T\tnotes.txt", "{stderr}");
    assert_eq!(index_mode(dir.path(), "notes.txt"), "120000");
    assert_eq!(
        std::fs::read_link(dir.path().join("notes.txt")).unwrap(),
        Path::new("other.txt")
    );
    assert_clean_stash(dir.path(), &stderr);
}

/// A symbolic link to a missing file is a staged path like any other: the hook
/// does not take it for a file that a command deleted.
#[test]
fn file_replaced_by_dangling_link_stays_staged() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ true\n");
    stage_file_to_link(dir.path(), "missing.txt");

    let stderr = run_hook_ok(dir.path());

    assert!(!stderr.contains("warning"), "unexpected warning: {stderr}");
    assert_eq!(staged_status(dir.path()), "T\tnotes.txt", "{stderr}");
    assert_eq!(index_mode(dir.path(), "notes.txt"), "120000");
    assert_clean_stash(dir.path(), &stderr);
}

/// The type changed path is passed to the commands with the other staged
/// files.
#[test]
fn type_changed_path_is_passed_to_commands() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ printf '%s\\n' \"$@\" > .git/args.txt\n");
    stage_file_to_link(dir.path(), "other.txt");

    let stderr = run_hook_ok(dir.path());

    assert_eq!(
        std::fs::read_to_string(dir.path().join(".git/args.txt")).unwrap(),
        "notes.txt\n",
        "{stderr}"
    );
    assert_eq!(staged_status(dir.path()), "T\tnotes.txt", "{stderr}");
}

/// A symbolic link replaced by a regular file is formatted and staged like any
/// other staged file, and is not reported as changed outside the staged set.
#[test]
fn link_replaced_by_file_is_formatted_and_staged() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ printf 'formatted\\n' > link.txt\n");
    std::fs::remove_file(dir.path().join("link.txt")).unwrap();
    std::fs::write(dir.path().join("link.txt"), "plain file\n").unwrap();
    git(dir.path(), &["add", "--", "link.txt"]);

    let stderr = run_hook_ok(dir.path());

    assert!(!stderr.contains("warning"), "unexpected warning: {stderr}");
    assert_eq!(staged_status(dir.path()), "T\tlink.txt", "{stderr}");
    assert_eq!(index_mode(dir.path(), "link.txt"), "100644");
    assert_eq!(git(dir.path(), &["show", ":link.txt"]), "formatted");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("notes.txt")).unwrap(),
        "notes committed\n"
    );
    assert_clean_stash(dir.path(), &stderr);
}

/// A regular file replaced by a submodule entry is refused like a staged
/// submodule, before the hook changes anything.
#[test]
fn file_replaced_by_submodule_entry_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ true\n");
    let head = git(dir.path(), &["rev-parse", "HEAD"]);
    git(
        dir.path(),
        &[
            "update-index",
            "--cacheinfo",
            &format!("160000,{head},notes.txt"),
        ],
    );

    let (is_success, stderr) = run_hook(dir.path());

    assert!(!is_success, "hook must fail: {stderr}");
    assert!(
        stderr.contains("does not support submodule entries"),
        "{stderr}"
    );
    assert_eq!(staged_status(dir.path()), "T\tnotes.txt", "{stderr}");
    assert_eq!(index_mode(dir.path(), "notes.txt"), "160000");
}
