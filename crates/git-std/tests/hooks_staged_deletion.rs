//! #632 — a fix-mode pre-commit hook handles a path that is staged as deleted
//! while its file is still in the work tree.
//!
//! `git stash push` writes the committed file back to that path, and
//! `git stash apply` would then refuse to restore the untracked copy over it.
//! Each test stages such a deletion, runs a pre-commit hook, and checks that
//! the deletion stays staged, that the file on disk keeps its content, and
//! that the stash list is empty.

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

/// Commit `notes.txt`, `old.txt` and `staged.txt`, write the hook, and stage a
/// change of `staged.txt`.
fn init_repo(dir: &Path, hook_lines: &str) {
    git(dir, &["init"]);
    git(dir, &["config", "user.name", "Test"]);
    git(dir, &["config", "user.email", "test@test.com"]);
    for file in ["notes.txt", "old.txt", "staged.txt"] {
        std::fs::write(dir.join(file), format!("{file} committed\n")).unwrap();
    }
    git(dir, &["add", "."]);
    git(dir, &["commit", "-m", "initial"]);
    std::fs::create_dir_all(dir.join(".githooks")).unwrap();
    std::fs::write(dir.join(".githooks/pre-commit.hooks"), hook_lines).unwrap();
    std::fs::write(dir.join("staged.txt"), "staged.txt staged\n").unwrap();
    git(dir, &["add", "--", "staged.txt"]);
}

/// Run the hook in `cwd`, expect success, and return the standard error.
fn run_hook_ok(cwd: &Path) -> String {
    let output = Command::cargo_bin("git-std")
        .unwrap()
        .args(["--color", "never", "hook", "run", "pre-commit"])
        .current_dir(cwd)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(output.status.success(), "hook failed: {stderr}");
    stderr
}

fn stash_list(dir: &Path) -> String {
    git(dir, &["stash", "list"])
}

fn backup(dir: &Path) -> Option<String> {
    let output = StdCommand::new("git")
        .current_dir(dir)
        .args(["rev-parse", "--verify", "--quiet", "refs/git-std/backup"])
        .output()
        .unwrap();
    output
        .status
        .success()
        .then(|| String::from_utf8(output.stdout).unwrap().trim().to_string())
}

fn staged_status(dir: &Path) -> String {
    git(dir, &["diff", "--cached", "--name-status", "--no-renames"])
}

fn read(dir: &Path, file: &str) -> String {
    std::fs::read_to_string(dir.join(file)).unwrap()
}

/// `git rm --cached` keeps the file on disk. A command that does not touch it
/// leaves it untracked with its content, and the deletion stays staged.
#[test]
fn removed_from_index_file_survives_noop_command() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ true\n");
    git(dir.path(), &["rm", "--cached", "--quiet", "notes.txt"]);

    let stderr = run_hook_ok(dir.path());

    assert!(!stderr.contains("warning"), "unexpected warning: {stderr}");
    assert!(
        staged_status(dir.path()).contains("D\tnotes.txt"),
        "deletion must stay staged: {stderr}"
    );
    assert_eq!(read(dir.path(), "notes.txt"), "notes.txt committed\n");
    assert_eq!(
        git(dir.path(), &["status", "--porcelain", "--", "notes.txt"]),
        "D  notes.txt\n?? notes.txt"
    );
    assert_eq!(stash_list(dir.path()), "", "stash left: {stderr}");
    assert_eq!(backup(dir.path()), None, "unexpected backup: {stderr}");
}

/// The file differs from the committed content after `git rm --cached`. The
/// hook keeps that content.
#[test]
fn removed_from_index_file_keeps_edited_content() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ true\n");
    git(dir.path(), &["rm", "--cached", "--quiet", "notes.txt"]);
    std::fs::write(dir.path().join("notes.txt"), "my notes\n").unwrap();

    let stderr = run_hook_ok(dir.path());

    assert!(staged_status(dir.path()).contains("D\tnotes.txt"));
    assert_eq!(read(dir.path(), "notes.txt"), "my notes\n");
    assert_eq!(stash_list(dir.path()), "", "stash left: {stderr}");
    assert_eq!(backup(dir.path()), None, "unexpected backup: {stderr}");
}

/// A command that rewrites the untracked file is reported, and the original
/// content is saved in the untracked part of the backup.
#[test]
fn removed_from_index_file_changed_by_command_saves_backup() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ echo changed > notes.txt\n");
    git(dir.path(), &["rm", "--cached", "--quiet", "notes.txt"]);
    std::fs::write(dir.path().join("notes.txt"), "my notes\n").unwrap();

    let stderr = run_hook_ok(dir.path());

    assert!(
        stderr.contains("notes.txt: changed by a hook command but not staged"),
        "file not named: {stderr}"
    );
    assert_eq!(stash_list(dir.path()), "", "stash left: {stderr}");
    let sha = backup(dir.path()).unwrap_or_else(|| panic!("no backup saved: {stderr}"));
    assert_eq!(
        git(dir.path(), &["show", &format!("{sha}^3:notes.txt")]),
        "my notes"
    );
    assert!(staged_status(dir.path()).contains("D\tnotes.txt"));
    assert_eq!(read(dir.path(), "notes.txt"), "changed\n");
}

/// The hook runs from a subdirectory: the staged paths are relative to the
/// top of the work tree, not to the current directory, so the stash apply
/// still succeeds, the deletion stays staged, and the file keeps its content
/// (#638).
#[test]
fn removed_from_index_file_is_handled_from_a_subdirectory() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ true\n");
    git(dir.path(), &["rm", "--cached", "--quiet", "notes.txt"]);
    std::fs::write(dir.path().join("notes.txt"), "my notes\n").unwrap();
    std::fs::create_dir(dir.path().join("sub")).unwrap();
    std::fs::write(dir.path().join("sub/keep.txt"), "keep\n").unwrap();

    let stderr = run_hook_ok(&dir.path().join("sub"));

    assert_eq!(
        staged_status(dir.path()),
        "D\tnotes.txt\nM\tstaged.txt",
        "{stderr}"
    );
    assert_eq!(git(dir.path(), &["diff", "--name-only"]), "", "{stderr}");
    assert_eq!(read(dir.path(), "notes.txt"), "my notes\n");
    assert_eq!(stash_list(dir.path()), "", "stash left: {stderr}");
}

/// The deletion is staged again before the commands run, so the index holds
/// the stash content of the path only while the stash is applied. A run that
/// is stopped during a command then leaves the deletion staged.
#[test]
fn removed_from_index_file_is_staged_as_deleted_while_commands_run() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let record = outside.path().join("index.txt");
    let hook = format!(
        "~ git diff --cached --name-status --no-renames > '{}'\n",
        record.display()
    );
    init_repo(dir.path(), &hook);
    git(dir.path(), &["rm", "--cached", "--quiet", "notes.txt"]);
    std::fs::write(dir.path().join("notes.txt"), "my notes\n").unwrap();

    let stderr = run_hook_ok(dir.path());

    assert_eq!(
        std::fs::read_to_string(&record).unwrap(),
        "D\tnotes.txt\n",
        "{stderr}"
    );
    assert!(staged_status(dir.path()).contains("D\tnotes.txt"));
    assert_eq!(read(dir.path(), "notes.txt"), "my notes\n");
}

/// After `git mv`, the user creates a new file at the old name. The rename
/// stays staged and the new file stays untracked with its content.
#[test]
fn recreated_rename_source_survives() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ true\n");
    git(dir.path(), &["mv", "old.txt", "new.txt"]);
    std::fs::write(dir.path().join("old.txt"), "a new file\n").unwrap();

    let stderr = run_hook_ok(dir.path());

    let status = git(dir.path(), &["diff", "--cached", "--name-status"]);
    assert!(
        status.contains("old.txt\tnew.txt"),
        "rename must stay staged: {status}"
    );
    assert_eq!(read(dir.path(), "old.txt"), "a new file\n");
    assert_eq!(read(dir.path(), "new.txt"), "old.txt committed\n");
    assert_eq!(stash_list(dir.path()), "", "stash left: {stderr}");
    assert_eq!(backup(dir.path()), None, "unexpected backup: {stderr}");
}

/// A dangling symbolic link at the deleted path counts as a file on disk.
#[cfg(unix)]
#[test]
fn removed_from_index_dangling_symlink_survives() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ true\n");
    git(dir.path(), &["rm", "--cached", "--quiet", "notes.txt"]);
    std::fs::remove_file(dir.path().join("notes.txt")).unwrap();
    std::os::unix::fs::symlink("missing", dir.path().join("notes.txt")).unwrap();

    let stderr = run_hook_ok(dir.path());

    assert!(staged_status(dir.path()).contains("D\tnotes.txt"));
    assert_eq!(
        std::fs::read_link(dir.path().join("notes.txt")).unwrap(),
        Path::new("missing")
    );
    assert_eq!(stash_list(dir.path()), "", "stash left: {stderr}");
}

/// An ignored file at a deleted path is not in the untracked part of the
/// stash. The hook leaves it to the stash apply, which keeps its content.
#[test]
fn removed_from_index_ignored_file_keeps_content() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ true\n");
    std::fs::write(dir.path().join(".git/info/exclude"), "notes.txt\n").unwrap();
    git(dir.path(), &["rm", "--cached", "--quiet", "notes.txt"]);
    std::fs::write(dir.path().join("notes.txt"), "my notes\n").unwrap();

    let stderr = run_hook_ok(dir.path());

    assert!(staged_status(dir.path()).contains("D\tnotes.txt"));
    assert_eq!(read(dir.path(), "notes.txt"), "my notes\n");
    assert_eq!(stash_list(dir.path()), "", "stash left: {stderr}");
}
