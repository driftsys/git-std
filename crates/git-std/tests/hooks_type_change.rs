//! #633 — a fix-mode pre-commit hook keeps a staged type change, such as a
//! regular file replaced by a symbolic link.
//!
//! `git stash push` writes the committed file back to the path, and
//! `git stash apply` restores the new type in the work tree only. The tests
//! stage a type change, or a symbolic link that the restage must not skip,
//! run a pre-commit hook, and check that the staged change stays staged and
//! that the stash list is empty.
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
    assert_eq!(git(dir.path(), &["show", ":notes.txt"]), "other.txt");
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
    assert_eq!(git(dir.path(), &["show", ":notes.txt"]), "missing.txt");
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
    assert_clean_stash(dir.path(), &stderr);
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
    assert_clean_stash(dir.path(), &stderr);
}

/// A submodule entry replaced by a regular file is not a staged submodule:
/// the hook accepts it and keeps the type change staged.
#[test]
fn submodule_entry_replaced_by_file_stays_staged() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ true\n");
    let head = git(dir.path(), &["rev-parse", "HEAD"]);
    git(
        dir.path(),
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("160000,{head},module"),
        ],
    );
    git(
        dir.path(),
        &["commit", "--quiet", "-m", "add a submodule entry"],
    );
    git(dir.path(), &["rm", "--cached", "--quiet", "module"]);
    std::fs::write(dir.path().join("module"), "now a file\n").unwrap();
    git(dir.path(), &["add", "--", "module"]);

    let stderr = run_hook_ok(dir.path());

    assert!(!stderr.contains("warning"), "unexpected warning: {stderr}");
    assert_eq!(staged_status(dir.path()), "T\tmodule", "{stderr}");
    assert_eq!(index_mode(dir.path(), "module"), "100644");
    assert_eq!(git(dir.path(), &["show", ":module"]), "now a file");
    assert_clean_stash(dir.path(), &stderr);
}

/// A new symbolic link to a missing file, and a symbolic link retargeted to a
/// missing file, are staged again like any other staged path.
#[test]
fn added_and_retargeted_dangling_links_stay_staged() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ true\n");
    symlink("missing.txt", dir.path().join("new.txt")).unwrap();
    std::fs::remove_file(dir.path().join("link.txt")).unwrap();
    symlink("gone.txt", dir.path().join("link.txt")).unwrap();
    git(dir.path(), &["add", "--", "new.txt", "link.txt"]);

    let stderr = run_hook_ok(dir.path());

    assert!(!stderr.contains("warning"), "unexpected warning: {stderr}");
    assert_eq!(
        staged_status(dir.path()),
        "M\tlink.txt\nA\tnew.txt",
        "{stderr}"
    );
    assert_eq!(git(dir.path(), &["show", ":new.txt"]), "missing.txt");
    assert_eq!(git(dir.path(), &["show", ":link.txt"]), "gone.txt");
    assert_clean_stash(dir.path(), &stderr);
}

/// A staged type change keeps an unstaged edit of the same path: the command
/// sees the staged link target, the index keeps it, and the work tree gets
/// the edited one back.
#[test]
fn type_change_with_unstaged_retarget_keeps_both() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ readlink notes.txt > .git/seen.txt\n");
    stage_file_to_link(dir.path(), "other.txt");
    std::fs::remove_file(dir.path().join("notes.txt")).unwrap();
    symlink("link.txt", dir.path().join("notes.txt")).unwrap();

    let stderr = run_hook_ok(dir.path());

    assert!(!stderr.contains("warning"), "unexpected warning: {stderr}");
    assert_eq!(
        std::fs::read_to_string(dir.path().join(".git/seen.txt")).unwrap(),
        "other.txt\n"
    );
    let recovery_dirs = std::fs::read_dir(dir.path().join(".git"))
        .unwrap()
        .filter(|entry| {
            entry
                .as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with("git-std-hook-")
        })
        .count();
    assert_eq!(recovery_dirs, 0, "recovery directory left: {stderr}");
    assert_eq!(staged_status(dir.path()), "T\tnotes.txt", "{stderr}");
    assert_eq!(git(dir.path(), &["show", ":notes.txt"]), "other.txt");
    assert_eq!(
        std::fs::read_link(dir.path().join("notes.txt")).unwrap(),
        Path::new("link.txt")
    );
    assert_clean_stash(dir.path(), &stderr);
}

/// A failing fix command stops the hook. The type change is staged again
/// before the hook exits.
#[test]
fn failing_command_keeps_the_type_change_staged() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ false\n");
    stage_file_to_link(dir.path(), "other.txt");

    let (is_success, stderr) = run_hook(dir.path());

    assert!(!is_success, "hook must fail: {stderr}");
    assert_eq!(staged_status(dir.path()), "T\tnotes.txt", "{stderr}");
    assert_eq!(git(dir.path(), &["show", ":notes.txt"]), "other.txt");
    assert_clean_stash(dir.path(), &stderr);
}
