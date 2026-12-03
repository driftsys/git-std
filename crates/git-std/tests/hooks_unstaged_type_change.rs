//! #646 — a fix-mode pre-commit hook keeps an unstaged type change of a
//! staged path, such as a staged symbolic link that the work tree replaces
//! with a regular file.
//!
//! The hook saves the unstaged edits of staged files as a patch and reverses
//! it, so the commands see the staged content. `git apply --reverse` does not
//! turn a regular file back into a symbolic link. Each test checks that the
//! commands see the staged entry, that the staged entry stays staged, that
//! the unstaged entry comes back, and that the stash list is empty.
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

/// A command that records the type and content of `notes.txt` as the command
/// sees it.
const RECORD: &str = "~ if [ -L notes.txt ]; then echo \"link $(readlink notes.txt)\"; \
                      else echo \"file $(cat notes.txt)\"; fi > .git/seen.txt\n";

/// Commit `notes.txt` and `other.txt`, and write the hook.
fn init_repo(dir: &Path) {
    git(dir, &["init"]);
    git(dir, &["config", "user.name", "Test"]);
    git(dir, &["config", "user.email", "test@test.com"]);
    std::fs::write(dir.join("notes.txt"), "notes committed\n").unwrap();
    std::fs::write(dir.join("other.txt"), "other committed\n").unwrap();
    git(dir, &["add", "."]);
    git(dir, &["commit", "-m", "initial"]);
    std::fs::create_dir_all(dir.join(".githooks")).unwrap();
    std::fs::write(dir.join(".githooks/pre-commit.hooks"), RECORD).unwrap();
}

/// Put a symbolic link to `other.txt` at `path`, replacing what is there.
fn put_link(dir: &Path, path: &str) {
    let _ = std::fs::remove_file(dir.join(path));
    symlink("other.txt", dir.join(path)).unwrap();
}

/// Put a regular file with `content` at `path`, replacing what is there.
fn put_file(dir: &Path, path: &str, content: &str) {
    let _ = std::fs::remove_file(dir.join(path));
    std::fs::write(dir.join(path), content).unwrap();
}

/// Run the hook in `cwd` and return whether it succeeded and its standard
/// error.
fn run_hook(cwd: &Path) -> (Option<i32>, String) {
    let output = Command::cargo_bin("git-std")
        .unwrap()
        .args(["--color", "never", "hook", "run", "pre-commit"])
        .current_dir(cwd)
        .output()
        .unwrap();
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

fn run_hook_ok(cwd: &Path) -> String {
    let (code, stderr) = run_hook(cwd);
    assert_eq!(code, Some(0), "hook failed: {stderr}");
    assert!(!stderr.contains("warning"), "unexpected warning: {stderr}");
    stderr
}

fn seen(dir: &Path) -> String {
    std::fs::read_to_string(dir.join(".git/seen.txt")).unwrap()
}

fn porcelain(dir: &Path, path: &str) -> String {
    git(dir, &["status", "--porcelain", "--", path])
}

fn index_mode(dir: &Path, path: &str) -> String {
    let entry = git(dir, &["ls-files", "--stage", "--", path]);
    entry.split(' ').next().unwrap_or_default().to_string()
}

fn assert_clean_stash(dir: &Path, stderr: &str) {
    assert_eq!(git(dir, &["stash", "list"]), "", "stash left: {stderr}");
}

/// A file replaced by a symbolic link is staged, then the link is replaced by
/// a regular file in the work tree.
#[test]
fn staged_link_type_change_with_unstaged_file() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    put_link(dir.path(), "notes.txt");
    git(dir.path(), &["add", "--", "notes.txt"]);
    put_file(dir.path(), "notes.txt", "plain\n");

    let stderr = run_hook_ok(dir.path());

    assert_eq!(seen(dir.path()), "link other.txt\n", "{stderr}");
    assert_eq!(porcelain(dir.path(), "notes.txt"), "TT notes.txt");
    assert_eq!(index_mode(dir.path(), "notes.txt"), "120000");
    assert_eq!(git(dir.path(), &["show", ":notes.txt"]), "other.txt");
    assert!(
        dir.path()
            .join("notes.txt")
            .symlink_metadata()
            .unwrap()
            .is_file()
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("notes.txt")).unwrap(),
        "plain\n"
    );
    assert_clean_stash(dir.path(), &stderr);
}

/// A new symbolic link is staged, then replaced by a regular file in the work
/// tree.
#[test]
fn staged_new_link_with_unstaged_file() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    std::fs::write(
        dir.path().join(".githooks/pre-commit.hooks"),
        RECORD.replace("notes.txt", "new.txt"),
    )
    .unwrap();
    put_link(dir.path(), "new.txt");
    git(dir.path(), &["add", "--", "new.txt"]);
    put_file(dir.path(), "new.txt", "plain\n");

    let stderr = run_hook_ok(dir.path());

    assert_eq!(seen(dir.path()), "link other.txt\n", "{stderr}");
    assert_eq!(porcelain(dir.path(), "new.txt"), "AT new.txt");
    assert_eq!(index_mode(dir.path(), "new.txt"), "120000");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("new.txt")).unwrap(),
        "plain\n"
    );
    assert_clean_stash(dir.path(), &stderr);
}

/// A regular file is staged, then replaced by a symbolic link in the work
/// tree. The reverse patch already handled this direction before #646; the
/// test pins that the hook still keeps both entries.
#[test]
fn staged_file_with_unstaged_link() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    put_file(dir.path(), "notes.txt", "staged\n");
    git(dir.path(), &["add", "--", "notes.txt"]);
    put_link(dir.path(), "notes.txt");

    let stderr = run_hook_ok(dir.path());

    assert_eq!(seen(dir.path()), "file staged\n", "{stderr}");
    assert_eq!(porcelain(dir.path(), "notes.txt"), "MT notes.txt");
    assert_eq!(git(dir.path(), &["show", ":notes.txt"]), "staged");
    assert_eq!(
        std::fs::read_link(dir.path().join("notes.txt")).unwrap(),
        Path::new("other.txt")
    );
    assert_clean_stash(dir.path(), &stderr);
}

/// The hook runs from a subdirectory: the staged link is written under the
/// top of the work tree.
#[test]
fn staged_link_with_unstaged_file_from_a_subdirectory() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    std::fs::create_dir(dir.path().join("sub")).unwrap();
    std::fs::write(dir.path().join("sub/keep.txt"), "keep\n").unwrap();
    git(dir.path(), &["add", "--", "sub/keep.txt"]);
    git(dir.path(), &["commit", "-m", "add sub"]);
    std::fs::write(
        dir.path().join(".githooks/pre-commit.hooks"),
        format!("~ cd .. && {}", RECORD.trim_start_matches("~ ")),
    )
    .unwrap();
    put_link(dir.path(), "notes.txt");
    git(dir.path(), &["add", "--", "notes.txt"]);
    put_file(dir.path(), "notes.txt", "plain\n");

    let stderr = run_hook_ok(&dir.path().join("sub"));

    assert_eq!(seen(dir.path()), "link other.txt\n", "{stderr}");
    assert_eq!(porcelain(dir.path(), "notes.txt"), "TT notes.txt");
    assert_eq!(index_mode(dir.path(), "notes.txt"), "120000");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("notes.txt")).unwrap(),
        "plain\n"
    );
    assert_clean_stash(dir.path(), &stderr);
}

/// A failing fix command stops the hook. The staged link stays staged and
/// the regular file comes back on disk, without a false report that the
/// formatters changed the edited lines.
#[test]
fn failing_command_keeps_staged_link_and_unstaged_file() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    std::fs::write(
        dir.path().join(".githooks/pre-commit.hooks"),
        format!("{RECORD}~ false\n"),
    )
    .unwrap();
    put_link(dir.path(), "notes.txt");
    git(dir.path(), &["add", "--", "notes.txt"]);
    put_file(dir.path(), "notes.txt", "plain\n");

    let (code, stderr) = run_hook(dir.path());

    assert_eq!(
        code,
        Some(1),
        "the failing command sets the exit code: {stderr}"
    );
    assert!(stderr.contains("false (exit 1)"), "{stderr}");
    assert!(!stderr.contains("formatters changed"), "{stderr}");
    assert_eq!(seen(dir.path()), "link other.txt\n", "{stderr}");
    assert_eq!(porcelain(dir.path(), "notes.txt"), "TT notes.txt");
    assert_eq!(index_mode(dir.path(), "notes.txt"), "120000");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("notes.txt")).unwrap(),
        "plain\n"
    );
    assert_clean_stash(dir.path(), &stderr);
}

/// A `git` wrapper first in `PATH` that fails `git restore --source`.
fn failing_restore() -> tempfile::TempDir {
    use std::os::unix::fs::PermissionsExt;

    let tools = tempfile::tempdir().unwrap();
    let real_git = String::from_utf8(
        StdCommand::new("sh")
            .args(["-c", "command -v git"])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    let wrapper = tools.path().join("git");
    std::fs::write(
        &wrapper,
        format!(
            "#!/bin/sh\ncase \"$*\" in \"restore --source\"*) \
             printf 'simulated\\nfailure\\n' >&2; exit 1;; esac\nexec {} \"$@\"\n",
            real_git.trim()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
    tools
}

/// `git restore` fails while the hook writes the staged link. The hook names
/// the step with the message of Git on one line, and restores the staged link
/// and the unstaged file.
#[test]
fn failed_restore_is_reported_and_rolled_back() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    put_link(dir.path(), "notes.txt");
    git(dir.path(), &["add", "--", "notes.txt"]);
    put_file(dir.path(), "notes.txt", "plain\n");
    let tools = failing_restore();

    let output = Command::cargo_bin("git-std")
        .unwrap()
        .args(["--color", "never", "hook", "run", "pre-commit"])
        .current_dir(dir.path())
        .env(
            "PATH",
            format!(
                "{}:{}",
                tools.path().display(),
                std::env::var("PATH").unwrap()
            ),
        )
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();

    assert!(!output.status.success(), "hook must fail: {stderr}");
    assert!(
        stderr.contains("failed to isolate staged content of type changes: simulated; failure"),
        "{stderr}"
    );
    assert!(!dir.path().join(".git/seen.txt").exists(), "a command ran");
    assert_eq!(porcelain(dir.path(), "notes.txt"), "TT notes.txt");
    assert_eq!(index_mode(dir.path(), "notes.txt"), "120000");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("notes.txt")).unwrap(),
        "plain\n"
    );
}
