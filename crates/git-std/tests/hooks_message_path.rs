//! `{msg}` in the commands of the `commit-msg` hook, with a path that `sh` would split
//! or change.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::Path;

/// Characters that have a meaning in `sh`, also between quotes.
const DIRECTORY: &str = "my 'repo' \"$HOME\" `id` $(id) \\ & ; * é";

fn git(path: &Path, args: &[&str]) -> std::process::Output {
    let program = assert_cmd::cargo::cargo_bin("git-std");
    let paths = std::env::var_os("PATH").unwrap();
    let paths = std::iter::once(program.parent().unwrap().to_path_buf())
        .chain(std::env::split_paths(&paths));
    std::process::Command::new("git")
        .args(args)
        .env("PATH", std::env::join_paths(paths).unwrap())
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env_remove("GIT_STD_SKIP_HOOKS")
        .current_dir(path)
        .output()
        .unwrap()
}

fn succeeds(path: &Path, args: &[&str]) {
    let output = git(path, args);
    assert!(output.status.success(), "{args:?}: {output:?}");
}

/// A linked worktree has an absolute path to the message.
#[test]
fn a_commit_works_in_a_linked_worktree() {
    let directory = tempfile::tempdir().unwrap();
    let repo = directory.path().join(DIRECTORY);
    std::fs::create_dir(&repo).unwrap();
    succeeds(&repo, &["init", "--quiet"]);
    succeeds(&repo, &["config", "user.name", "Test"]);
    succeeds(&repo, &["config", "user.email", "test@test.com"]);
    let hooks = "! git std lint --file {msg}\n! git std lint --file \"{msg}\"\n\
        ! git std lint --file '{msg}'\n! test -f \"\"{msg}'' && test -f \"{msg}\"\n";
    std::fs::create_dir(repo.join(".githooks")).unwrap();
    std::fs::write(repo.join(".githooks/commit-msg.hooks"), hooks).unwrap();
    let shim = repo.join(".githooks/commit-msg");
    let shim_text = "#!/bin/sh\nexec git std hook run commit-msg -- \"$@\"\n";
    std::fs::write(&shim, shim_text).unwrap();
    std::fs::set_permissions(&shim, std::fs::Permissions::from_mode(0o755)).unwrap();
    succeeds(&repo, &["config", "core.hooksPath", ".githooks"]);
    succeeds(&repo, &["add", "."]);
    succeeds(
        &repo,
        &["commit", "--quiet", "--allow-empty", "-m", "feat: add"],
    );

    succeeds(
        &repo,
        &["worktree", "add", "--quiet", "-b", "linked", "../linked"],
    );
    let linked = directory.path().join("linked");
    succeeds(
        &linked,
        &["commit", "--allow-empty", "-m", "feat: add in the worktree"],
    );
    let refused = git(&linked, &["commit", "--allow-empty", "-m", "not valid"]);
    assert_eq!(refused.status.code(), Some(1), "{refused:?}");
}
