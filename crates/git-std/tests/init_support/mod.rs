//! A repository in which `git std init` runs without a terminal.
#![allow(dead_code)] // Each test file uses only a part.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

pub const MARKER: &str = "<!-- git-std:bootstrap -->";

pub fn isolated(program: &str, dir: &Path) -> Command {
    let mut command = Command::new(program);
    command
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_COUNT", "1")
        .env("GIT_CONFIG_KEY_0", "core.excludesFile")
        .env("GIT_CONFIG_VALUE_0", "/dev/null")
        .env("GIT_STD_NO_UPDATE_CHECK", "1")
        // With this variable of the user, the hooks would run no commands.
        .env_remove("GIT_STD_SKIP_HOOKS");
    command
}

pub fn git(dir: &Path, args: &[&str]) -> String {
    let output = isolated("git", dir).args(args).output().unwrap();
    assert!(output.status.success(), "git {args:?}: {output:?}");
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// Run `git std init` with `args`, and select the hooks in `selected`. Returns the
/// exit code and the messages.
pub fn init(dir: &Path, selected: &str, args: &[&str]) -> (i32, String) {
    let Output { status, stderr, .. } = isolated(env!("CARGO_BIN_EXE_git-std"), dir)
        .env("GIT_STD_HOOKS_ENABLE", selected)
        .args(["--color", "never", "init"])
        .args(args)
        .output()
        .unwrap();
    let messages = String::from_utf8_lossy(&stderr).into_owned();
    (status.code().unwrap(), messages)
}

/// A repository with one commit of `files`.
pub fn repository(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init", "-q"]);
    git(root, &["config", "user.name", "Test"]);
    git(root, &["config", "user.email", "test@example.com"]);
    git(root, &["config", "commit.gpgsign", "false"]);
    for (name, content) in files {
        write(root, name, content);
    }
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "chore: start", "--allow-empty"]);
    dir
}

pub fn write(root: &Path, name: &str, content: &str) {
    let path = root.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

pub fn read(root: &Path, name: &str) -> String {
    String::from_utf8_lossy(&fs::read(root.join(name)).unwrap()).into_owned()
}

pub fn staged(root: &Path) -> String {
    git(root, &["diff", "--cached", "--name-only"])
}

/// A repository after a first `init` and a commit of its files.
pub fn initialized(files: &[(&str, &str)]) -> tempfile::TempDir {
    let repo = repository(files);
    let (code, messages) = init(repo.path(), "pre-commit", &[]);
    assert_eq!(code, 0, "{messages}");
    git(repo.path(), &["commit", "-qnm", "chore: set up"]);
    assert_eq!(git(repo.path(), &["status", "--porcelain"]), "");
    repo
}
