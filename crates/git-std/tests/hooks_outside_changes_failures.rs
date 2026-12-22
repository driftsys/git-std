//! #635 — a fix-mode hook keeps its stash and names it, with the command that
//! shows it, when a step of the comparison with files outside the staged set
//! fails, or when saving the backup fails. When the stash cannot be dropped
//! after the backup is saved, the error names the backup.
//!
//! Each test puts a `git` wrapper first in `PATH` that fails one step.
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

/// Commit `staged.txt`, write a hook whose command changes the untracked
/// file `notes.txt`, and stage a change of `staged.txt`. The stash then has an
/// untracked part, so every step of the comparison runs, and the backup is
/// saved.
fn init_repo(dir: &Path) {
    git(dir, &["init"]);
    git(dir, &["config", "user.name", "Test"]);
    git(dir, &["config", "user.email", "test@test.com"]);
    std::fs::write(dir.join("staged.txt"), "committed\n").unwrap();
    git(dir, &["add", "."]);
    git(dir, &["commit", "-m", "initial"]);
    std::fs::create_dir_all(dir.join(".githooks")).unwrap();
    std::fs::write(
        dir.join(".githooks/pre-commit.hooks"),
        "~ echo changed > notes.txt\n",
    )
    .unwrap();
    std::fs::write(dir.join("staged.txt"), "staged\n").unwrap();
    git(dir, &["add", "--", "staged.txt"]);
    std::fs::write(dir.join("notes.txt"), "my notes\n").unwrap();
}

/// The arguments that the hook passes before every comparison command.
const COMPARE: &str = "-c diff.autoRefreshIndex=true -c diff.relative=false ";

/// A `git` wrapper whose `case "$*" in` statement has the given arms. A
/// command that no arm stops runs the real `git`.
fn git_wrapper(arms: &str) -> tempfile::TempDir {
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
            "#!/bin/sh\ncase \"$*\" in\n{arms}\nesac\nexec {} \"$@\"\n",
            real_git.trim()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
    tools
}

/// A case arm that fails the commands that match `pattern`.
fn fail(pattern: &str) -> String {
    format!("{pattern}) echo 'simulated failure' >&2; exit 1;;")
}

fn run_hook(dir: &Path, tools: &tempfile::TempDir, format: &str) -> std::process::Output {
    let path = format!(
        "{}:{}",
        tools.path().display(),
        std::env::var("PATH").unwrap()
    );
    Command::cargo_bin("git-std")
        .unwrap()
        .args([
            "--color",
            "never",
            "hook",
            "run",
            "pre-commit",
            "--format",
            format,
        ])
        .env("PATH", path)
        .current_dir(dir)
        .output()
        .unwrap()
}

fn stash_top(dir: &Path) -> String {
    git(dir, &["rev-parse", "stash@{0}"])
}

/// Run the hook with the wrapper, and check that it exits with code 2, keeps
/// the stash, and names it in the error with the command that shows it.
fn assert_keeps_stash(arms: &str) {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    let tools = git_wrapper(arms);

    let output = run_hook(dir.path(), &tools, "text");

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "{stderr}");
    let sha = stash_top(dir.path());
    assert!(
        stderr.contains(&format!("the fix-mode stash ({sha}) is kept")),
        "stash not named: {stderr}"
    );
    assert!(
        stderr.contains(&format!("`git stash show -p {sha}`")),
        "no command to show the stash: {stderr}"
    );
    assert!(
        stderr.contains(&format!(
            "untracked files are in `{sha}^3` (`git show {sha}^3`)"
        )),
        "no command to show the untracked files: {stderr}"
    );
    assert_eq!(
        git(dir.path(), &["show", &format!("{sha}^3:notes.txt")]),
        "my notes"
    );
}

/// When the stash has no commit for untracked files, which older Git versions
/// do not create, the error does not name one. The wrapper answers that the
/// commit does not exist.
#[test]
fn failed_comparison_without_untracked_part_names_none() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    let tools = git_wrapper(&format!(
        "\"rev-parse --verify --quiet \"*\"^3\") exit 1;;\n{}",
        fail(&format!("\"{COMPARE}diff --cached \"*"))
    ));

    let output = run_hook(dir.path(), &tools, "text");

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "{stderr}");
    let sha = stash_top(dir.path());
    assert!(
        stderr.contains(&format!("`git stash show -p {sha}`")),
        "no command to show the stash: {stderr}"
    );
    assert!(
        !stderr.contains("untracked files are in"),
        "names a commit for untracked files: {stderr}"
    );
}

#[test]
fn failed_tracked_comparison_keeps_the_stash() {
    // The comparison of the tracked files ends with the stash commit alone;
    // the comparison of the edits names `<stash>^2` first.
    assert_keeps_stash(&format!(
        "\"{COMPARE}diff --name-only -z --no-renames --ignore-submodules \"*\"^2 \"*) ;;\n{}",
        fail(&format!(
            "\"{COMPARE}diff --name-only -z --no-renames --ignore-submodules \"*"
        ))
    ));
}

#[test]
fn failed_edit_comparison_keeps_the_stash() {
    assert_keeps_stash(&fail(&format!(
        "\"{COMPARE}diff --name-only -z --no-renames --ignore-submodules \"*\"^2 \"*"
    )));
}

#[test]
fn failed_index_comparison_keeps_the_stash() {
    assert_keeps_stash(&fail(&format!("\"{COMPARE}diff --cached \"*")));
}

#[test]
fn failed_untracked_part_lookup_keeps_the_stash() {
    // Exit code 1 means that the revision does not exist, so the wrapper
    // uses the code of a real error.
    assert_keeps_stash(
        "\"rev-parse --verify --quiet \"*\"^3\") echo 'simulated failure' >&2; exit 128;;",
    );
}

#[test]
fn failed_untracked_index_read_keeps_the_stash() {
    assert_keeps_stash(&fail(&format!("\"{COMPARE}read-tree \"*")));
}

#[test]
fn failed_untracked_comparison_keeps_the_stash() {
    assert_keeps_stash(&fail(&format!(
        "\"{COMPARE}diff --name-only -z --no-renames\""
    )));
}

/// The JSON error of a failed backup names the stash, the command that shows
/// it and the commit that holds untracked files, has no `backup` field, and
/// the hook exits with code 2.
#[test]
fn json_failed_backup_names_the_kept_stash() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    let tools = git_wrapper(&fail("\"update-ref --create-reflog \"*"));

    let output = run_hook(dir.path(), &tools, "json");

    assert_eq!(output.status.code(), Some(2));
    let document: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let message = document["diagnostics"][0]["message"].as_str().unwrap();
    let sha = stash_top(dir.path());
    assert!(
        message.contains("failed to save the fix-mode backup"),
        "{message}"
    );
    assert!(
        message.contains(&format!("untracked files are in `{sha}^3`")),
        "{message}"
    );
    assert!(document.get("backup").is_none(), "{document}");
    assert!(
        message.contains(&format!("the fix-mode stash ({sha}) is kept")),
        "{message}"
    );
    assert!(
        message.contains(&format!("`git stash show -p {sha}`")),
        "{message}"
    );
}

#[test]
fn failed_backup_keeps_the_stash() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    let tools = git_wrapper(&fail("\"update-ref --create-reflog \"*"));

    let output = run_hook(dir.path(), &tools, "text");

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "{stderr}");
    let sha = stash_top(dir.path());
    assert!(
        stderr.contains("failed to save the fix-mode backup"),
        "{stderr}"
    );
    assert!(
        stderr.contains(&format!("`git stash show -p {sha}`")),
        "no command to show the stash: {stderr}"
    );
}

/// The JSON error of a failed comparison names the stash and the command
/// that shows it, and the hook exits with code 2.
#[test]
fn json_failure_names_the_kept_stash_and_the_command() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    let tools = git_wrapper(&fail(&format!("\"{COMPARE}read-tree \"*")));

    let output = run_hook(dir.path(), &tools, "json");

    assert_eq!(output.status.code(), Some(2));
    let document: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let message = document["diagnostics"][0]["message"].as_str().unwrap();
    let sha = stash_top(dir.path());
    assert!(
        message.contains(&format!("the fix-mode stash ({sha}) is kept")),
        "{message}"
    );
    assert!(
        message.contains(&format!("`git stash show -p {sha}`")),
        "{message}"
    );
}

/// When the stash cannot be dropped after the backup is saved, the error
/// names the backup, and the backup and the stash both hold the content.
#[test]
fn failed_drop_after_backup_names_the_backup() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    let tools = git_wrapper(&fail("\"stash drop\"*"));

    let output = run_hook(dir.path(), &tools, "text");

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "{stderr}");
    let sha = stash_top(dir.path());
    assert!(
        stderr.contains(&format!(
            "the original content is saved in refs/git-std/backup ({sha})"
        )),
        "backup not named: {stderr}"
    );
    assert!(
        stderr.contains(&format!("`git restore --source={sha} -- <file>`")),
        "no restore command: {stderr}"
    );
    assert!(
        stderr.contains(&format!("`--source={sha}^3` for an untracked file")),
        "no restore source for untracked files: {stderr}"
    );
    // The untracked file of the fixture is in the part that the hint names.
    assert_eq!(
        git(dir.path(), &["show", &format!("{sha}^3:notes.txt")]),
        "my notes"
    );
    assert_eq!(git(dir.path(), &["rev-parse", "refs/git-std/backup"]), sha);
}

/// In JSON mode the drop failure is an error document without a `backup`
/// field, whose message names the backup and the restore command. The hook
/// writes nothing to standard error.
#[test]
fn json_failed_drop_after_backup_names_the_backup() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    let tools = git_wrapper(&fail("\"stash drop\"*"));

    let output = run_hook(dir.path(), &tools, "json");

    assert_eq!(output.status.code(), Some(2));
    let document: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let message = document["diagnostics"][0]["message"].as_str().unwrap();
    let sha = stash_top(dir.path());
    assert!(
        message.contains(&format!("saved in refs/git-std/backup ({sha})")),
        "{message}"
    );
    assert!(
        message.contains(&format!("`git restore --source={sha} -- <file>`")),
        "{message}"
    );
    assert!(document.get("backup").is_none(), "{document}");
    // Only the failing `git stash drop` writes to standard error; the hook
    // writes nothing there.
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        "simulated failure\n"
    );
}
