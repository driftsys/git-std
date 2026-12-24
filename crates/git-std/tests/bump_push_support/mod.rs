//! A repository and its remote for the tests of `git std bump --push`.

use std::path::{Path, PathBuf};
use std::process::Output;

/// Make Git ignore the configuration of the user and of the system.
const NO_USER_CONFIG: [(&str, &str); 2] = [
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
];

/// The configuration of each mode, and the tags that a bump creates.
pub const MODES: [(&str, &str); 2] = [
    ("", "v1.1.0\n"),
    (
        "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"a\"\n",
        "a@1.1.0\nv1.1.0\n",
    ),
];

pub fn git(path: &Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .args(args)
        .envs(NO_USER_CONFIG)
        .current_dir(path)
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap()
}

pub struct Fixture {
    pub _dir: tempfile::TempDir,
    pub repo: PathBuf,
    pub remote: PathBuf,
}

/// A repository at version 1.0.0 with one new commit, and a bare repository as
/// the remotes `origin` and `other`. The `post-bump` hook writes the tags of the
/// remote to a file.
pub fn fixture(config: &str) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let (repo, remote) = (dir.path().join("repo"), dir.path().join("remote.git"));
    std::fs::create_dir_all(repo.join("a")).unwrap();
    std::fs::create_dir(repo.join(".githooks")).unwrap();
    std::fs::create_dir(&remote).unwrap();
    git(&remote, &["init", "--quiet", "--bare"]);
    git(&repo, &["init", "--quiet", "--initial-branch=main"]);
    git(&repo, &["config", "user.name", "Test"]);
    git(&repo, &["config", "user.email", "test@test.com"]);
    git(&repo, &["config", "core.excludesFile", "/dev/null"]);
    for name in ["origin", "other"] {
        git(&repo, &["remote", "add", name, "../remote.git"]);
    }
    std::fs::write(repo.join(".git-std.toml"), config).unwrap();
    std::fs::write(repo.join("a/file"), "old\n").unwrap();
    let hook = "git ls-remote --tags --refs origin > .git/tags-at-post-bump\n";
    std::fs::write(repo.join(".githooks/post-bump.hooks"), hook).unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "--quiet", "-m", "chore: initialize"]);
    git(&repo, &["tag", "v1.0.0"]);
    git(&repo, &["tag", "a@1.0.0"]);
    std::fs::write(repo.join("a/file"), "new\n").unwrap();
    git(&repo, &["commit", "--quiet", "--all", "-m", "feat: add"]);
    Fixture {
        _dir: dir,
        repo,
        remote,
    }
}

pub fn bump(repo: &Path, args: &[&str]) -> Output {
    assert_cmd::Command::cargo_bin("git-std")
        .unwrap()
        .arg("bump")
        .args(args)
        .envs(NO_USER_CONFIG)
        .env("LC_ALL", "C")
        .env_remove("GIT_STD_SKIP_HOOKS")
        .current_dir(repo)
        .output()
        .unwrap()
}

pub fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}
