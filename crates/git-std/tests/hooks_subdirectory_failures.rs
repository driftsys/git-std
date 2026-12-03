//! #642 — a fix-mode pre-commit hook run from a subdirectory restores the
//! staged state when a step fails, as a run from the top of the work tree
//! does (#638).
//!
//! Each test runs the hook in `sub/` and makes it fail in one of these ways:
//! a command fails, a `git` wrapper first in `PATH` makes one or more Git
//! steps fail, or the saved unstaged edits do not apply again after the
//! formatter. The staged paths are at
//! the top of the work tree, so a restore step that runs in the current
//! directory instead of the top fails or changes the wrong files.
#![cfg(unix)]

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

/// Twelve lines, so that an edit at the end does not touch the first lines.
fn text(name: &str) -> String {
    (1..=12).map(|n| format!("{name} line {n}\n")).collect()
}

/// Commit `notes.txt`, `staged.txt` and `sub/keep.txt`, and write the hook.
fn init_repo(dir: &Path, hook_lines: &str) {
    git(dir, &["init"]);
    git(dir, &["config", "user.name", "Test"]);
    git(dir, &["config", "user.email", "test@test.com"]);
    std::fs::create_dir(dir.join("sub")).unwrap();
    for file in ["notes.txt", "staged.txt", "sub/keep.txt"] {
        std::fs::write(dir.join(file), text(file)).unwrap();
    }
    git(dir, &["add", "."]);
    git(dir, &["commit", "-m", "initial"]);
    std::fs::create_dir_all(dir.join(".githooks")).unwrap();
    std::fs::write(dir.join(".githooks/pre-commit.hooks"), hook_lines).unwrap();
}

/// A formatter that appends a line to each staged file. The staged paths are
/// relative to the top of the work tree, so it runs there.
const FORMATTER: &str = "~ cd \"$(git rev-parse --show-toplevel)\" && \
                         for f in \"$@\"; do echo formatted >> \"$f\"; done\n";

/// A `git` wrapper that fails when its arguments start with one of `prefixes`.
fn failing_git(prefixes: &[&str]) -> tempfile::TempDir {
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
    let patterns: Vec<String> = prefixes
        .iter()
        .map(|prefix| format!("\"{prefix}\"*"))
        .collect();
    let wrapper = tools.path().join("git");
    std::fs::write(
        &wrapper,
        format!(
            "#!/bin/sh\ncase \"$*\" in {}) echo 'simulated failure' >&2; exit 1;; esac\n\
             exec {} \"$@\"\n",
            patterns.join("|"),
            real_git.trim()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
    tools
}

/// Run the hook in `dir/sub`, with `tools` first in `PATH` when given, expect
/// a failure, and return the standard error.
fn run_failing_hook_in_subdirectory(dir: &Path, tools: Option<&Path>) -> String {
    let mut command = Command::cargo_bin("git-std").unwrap();
    command
        .args(["--color", "never", "hook", "run", "pre-commit"])
        .current_dir(dir.join("sub"));
    if let Some(tools) = tools {
        let path = format!("{}:{}", tools.display(), std::env::var("PATH").unwrap());
        command.env("PATH", path);
    }
    let output = command.output().unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(!output.status.success(), "hook must fail: {stderr}");
    stderr
}

/// The index, the status, and the content of `files` on disk.
fn snapshot(dir: &Path, files: &[&str]) -> Vec<String> {
    let mut parts = vec![
        git(dir, &["ls-files", "--stage"]),
        git(dir, &["status", "--porcelain", "--", ":!.githooks"]),
    ];
    for file in files {
        let content = std::fs::read(dir.join(file)).unwrap();
        parts.push(format!("{file}: {content:?}"));
    }
    parts
}

/// Stage new content of `staged.txt`, then append an unstaged line.
fn stage_with_unstaged_tail(dir: &Path) {
    let staged = format!("{}staged\n", text("staged.txt"));
    std::fs::write(dir.join("staged.txt"), &staged).unwrap();
    git(dir, &["add", "--", "staged.txt"]);
    std::fs::write(dir.join("staged.txt"), format!("{staged}unstaged tail\n")).unwrap();
}

/// The formatter appends a line where the unstaged edit also appends one, so
/// the edit does not apply again. The hook restores the index and the staged
/// file from the top of the work tree.
#[test]
fn unstaged_edit_conflict_restores_from_a_subdirectory() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), FORMATTER);
    stage_with_unstaged_tail(dir.path());
    let before = snapshot(dir.path(), &["staged.txt"]);

    let stderr = run_failing_hook_in_subdirectory(dir.path(), None);

    assert!(
        stderr.contains("restored the staged files and their unstaged edits"),
        "{stderr}"
    );
    assert!(!stderr.contains("failed to restore"), "{stderr}");
    assert_eq!(snapshot(dir.path(), &["staged.txt"]), before, "{stderr}");
    assert_eq!(git(dir.path(), &["stash", "list"]).lines().count(), 1);
}

/// The stash fails after the rename target was unstaged. The hook stages the
/// rename again from the top of the work tree.
#[test]
fn setup_failure_restores_a_rename_from_a_subdirectory() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ true\n");
    git(dir.path(), &["mv", "staged.txt", "renamed.txt"]);
    let before = snapshot(dir.path(), &["renamed.txt"]);
    let tools = failing_git(&["stash push"]);

    let stderr = run_failing_hook_in_subdirectory(dir.path(), Some(tools.path()));

    assert!(stderr.contains("failed to protect"), "{stderr}");
    assert!(!stderr.contains("failed to restore"), "{stderr}");
    assert_eq!(snapshot(dir.path(), &["renamed.txt"]), before, "{stderr}");
}

/// The stash apply fails after the hook staged the stash content of a path
/// staged as deleted (#632). Without unstaged edits, the rollback stages the
/// deletion again from the top of the work tree.
#[test]
fn stash_apply_failure_restages_a_deletion_from_a_subdirectory() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ true\n");
    git(dir.path(), &["rm", "--cached", "--quiet", "notes.txt"]);
    std::fs::write(dir.path().join("notes.txt"), "my notes\n").unwrap();
    let tools = failing_git(&["stash apply"]);

    let stderr = run_failing_hook_in_subdirectory(dir.path(), Some(tools.path()));

    assert!(stderr.contains("stash apply failed"), "{stderr}");
    assert!(!stderr.contains("failed to restore"), "{stderr}");
    assert_eq!(
        git(dir.path(), &["diff", "--cached", "--name-status"]),
        "D\tnotes.txt",
        "{stderr}"
    );
    let stash = git(dir.path(), &["rev-parse", "stash@{0}"]);
    assert!(stderr.contains(&stash), "names the stash: {stderr}");
}

/// Both steps of the setup rollback fail. The message names both failures.
#[test]
fn setup_rollback_reports_both_failures() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ true\n");
    git(dir.path(), &["mv", "staged.txt", "renamed.txt"]);
    git(dir.path(), &["rm", "--quiet", "notes.txt"]);
    let tools = failing_git(&["stash push", "add", "update-index"]);

    let stderr = run_failing_hook_in_subdirectory(dir.path(), Some(tools.path()));

    assert!(
        stderr.contains("failed to restore staged changes after setup failure"),
        "{stderr}"
    );
    assert!(
        stderr.contains("failed to re-stage renamed files"),
        "{stderr}"
    );
    assert!(stderr.contains("staged deletions may be lost"), "{stderr}");
}

/// A failing fix command stops the hook. The formatter output is staged and
/// the staged deletion stays staged, from the top of the work tree.
#[test]
fn fail_fast_restages_from_a_subdirectory() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), &format!("{FORMATTER}~ false\n"));
    std::fs::write(dir.path().join("staged.txt"), "staged\n").unwrap();
    git(dir.path(), &["add", "--", "staged.txt"]);
    git(dir.path(), &["rm", "--quiet", "notes.txt"]);

    let stderr = run_failing_hook_in_subdirectory(dir.path(), None);

    assert_eq!(
        git(dir.path(), &["diff", "--cached", "--name-status"]),
        "D\tnotes.txt\nM\tstaged.txt",
        "{stderr}"
    );
    assert_eq!(
        git(dir.path(), &["show", ":staged.txt"]),
        "staged\nformatted"
    );
    assert_eq!(git(dir.path(), &["diff", "--name-only"]), "", "{stderr}");
    assert!(!dir.path().join("notes.txt").exists());
}

/// The stash apply fails with a staged deletion whose file is still on disk
/// and with saved unstaged edits. The hook restores the index from its saved
/// tree, so the deletion stays staged, and the edits come back. The file at
/// the deleted path is untracked, so it is outside the staged set: its
/// content is in the untracked part of the stash, which the hook keeps and
/// names.
#[test]
fn stash_apply_failure_with_deletion_and_unstaged_edits_restores() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), FORMATTER);
    stage_with_unstaged_tail(dir.path());
    git(dir.path(), &["rm", "--cached", "--quiet", "notes.txt"]);
    std::fs::write(dir.path().join("notes.txt"), "my notes\n").unwrap();
    let index = git(dir.path(), &["ls-files", "--stage"]);
    let staged_content = std::fs::read(dir.path().join("staged.txt")).unwrap();
    let tools = failing_git(&["stash apply"]);

    let stderr = run_failing_hook_in_subdirectory(dir.path(), Some(tools.path()));

    assert!(stderr.contains("stash apply failed"), "{stderr}");
    assert!(
        stderr.contains("restored the staged files and their unstaged edits"),
        "{stderr}"
    );
    assert_eq!(git(dir.path(), &["ls-files", "--stage"]), index, "{stderr}");
    assert_eq!(
        std::fs::read(dir.path().join("staged.txt")).unwrap(),
        staged_content
    );
    let stash = git(dir.path(), &["rev-parse", "stash@{0}"]);
    assert!(stderr.contains(&stash), "names the stash: {stderr}");
    assert_eq!(
        git(dir.path(), &["show", &format!("{stash}^3:notes.txt")]),
        "my notes"
    );
}
