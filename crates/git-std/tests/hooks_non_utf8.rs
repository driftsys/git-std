//! #677 — Staged file names that are not valid UTF-8 in a pre-commit hook.
//!
//! The name is only in the index, because macOS cannot create such a file.
#![cfg(unix)]

use std::path::Path;

use assert_cmd::Command;

/// Write the arguments of the command to `args.out`, one on each line.
const PRINT_ARGS: &str = "printf '%s\\n' \"$@\" > args.out";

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

/// Create a repository whose only staged change adds `bad\xff.txt`, with a
/// pre-commit hook that has the given line.
fn repo_with_staged_name(hook_line: &str) -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    let path = repo.path();
    git(path, &["init"]);
    git(path, &["config", "user.name", "Test"]);
    git(path, &["config", "user.email", "test@test.com"]);
    std::fs::write(path.join("keep.txt"), "keep\n").unwrap();
    std::fs::write(path.join("old.txt"), "old\n").unwrap();
    git(path, &["add", "keep.txt", "old.txt"]);
    git(path, &["commit", "-m", "initial"]);
    std::fs::create_dir(path.join(".githooks")).unwrap();
    std::fs::write(path.join(".githooks/pre-commit.hooks"), hook_line).unwrap();

    let blob = git(path, &["rev-parse", ":keep.txt"]);
    let mut entry = format!("100644 {blob}\t").into_bytes();
    entry.extend_from_slice(b"bad\xff.txt\0");
    Command::new("git")
        .current_dir(path)
        .args(["update-index", "-z", "--index-info"])
        .write_stdin(entry)
        .assert()
        .success();
    repo
}

fn run_hook(path: &Path) -> assert_cmd::assert::Assert {
    Command::cargo_bin("git-std")
        .unwrap()
        .args(["--color", "never", "hook", "run", "pre-commit"])
        .current_dir(path)
        .assert()
}

#[test]
fn a_command_gets_the_name_unchanged() {
    let repo = repo_with_staged_name(&format!("{PRINT_ARGS}\n"));

    run_hook(repo.path()).success();

    let args = std::fs::read(repo.path().join("args.out")).unwrap();
    assert_eq!(args, b"bad\xff.txt\n");
}

#[test]
fn a_glob_matches_the_name_and_the_command_gets_it_unchanged() {
    let repo = repo_with_staged_name(&format!("{PRINT_ARGS}   *.txt\n"));

    run_hook(repo.path()).success();

    let args = std::fs::read(repo.path().join("args.out")).unwrap();
    assert_eq!(args, b"bad\xff.txt\n");
}

/// Run a hook that must refuse the name, and check that the command did not
/// run and that the index and the stash did not change.
fn assert_refused_unchanged(path: &Path) {
    let before = git(path, &["ls-files", "--stage"]);

    let assert = run_hook(path).failure();

    let stderr = String::from_utf8_lossy(&assert.get_output().stderr).into_owned();
    assert!(stderr.contains("not valid UTF-8"), "{stderr}");
    assert!(!path.join("args.out").exists(), "the command ran");
    assert_eq!(git(path, &["ls-files", "--stage"]), before);
    assert_eq!(git(path, &["stash", "list"]), "");
}

/// The staged rename shows that the hook refuses the name before it unstages
/// renames for the stash.
#[test]
fn fix_mode_refuses_an_added_name_and_keeps_a_staged_rename() {
    let repo = repo_with_staged_name(&format!("~ {PRINT_ARGS}\n"));
    git(repo.path(), &["mv", "old.txt", "new.txt"]);

    assert_refused_unchanged(repo.path());
}

/// Fix mode stashes the staged changes even when the glob skips the command.
#[test]
fn fix_mode_refuses_an_added_name_that_the_glob_does_not_match() {
    let repo = repo_with_staged_name(&format!("~ {PRINT_ARGS}   *.rs\n"));

    assert_refused_unchanged(repo.path());
}
