//! Repositories for the tests of versions in monorepo mode.

use std::path::Path;

use assert_cmd::Command;

/// Make Git ignore the configuration of the user and of the system.
const NO_USER_CONFIG: [(&str, &str); 2] = [
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
];

pub const BOTH: [&str; 2] = ["crates/a/change", "crates/b/change"];

pub fn git(path: &Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .args(args)
        .envs(NO_USER_CONFIG)
        .current_dir(path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

/// Create a repository with `files`, the root at version 3.0.0, the package `a`
/// at 1.0.0 and `b` at 2.0.0, and one new commit that changes `changed`.
pub fn repository(files: &[(&str, &str)], commit: &str, changed: &[&str]) -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    let path = repo.path();
    let write = |name: &str, content: &str| {
        let file = path.join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, content).unwrap();
    };
    git(path, &["init", "--quiet", "--initial-branch=main"]);
    git(path, &["config", "user.name", "Test"]);
    git(path, &["config", "user.email", "test@test.com"]);
    git(path, &["config", "core.excludesFile", "/dev/null"]);
    write(".git-std.toml", "monorepo = true\n");
    for (name, content) in files {
        write(name, content);
    }
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", "chore: initialize"]);
    for tag in ["v3.0.0", "a@1.0.0", "b@2.0.0"] {
        git(path, &["tag", tag]);
    }
    for name in changed {
        write(name, "new\n");
    }
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", commit]);
    repo
}

pub const CARGO_ROOT: &str = "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"2\"\n\n\
    [workspace.dependencies]\n\
    a = { path = \"crates/a\", version = \"1.0.0\" }\n\
    b = { path = \"crates/b\", version = \"2.0.0\" }\n";
pub const CARGO_A: &str = "[package]\nname = \"a\"\nversion = \"1.0.0\"\nedition = \"2021\"\n";
pub const CARGO_B: &str = "[package]\nname = \"b\"\nversion = \"2.0.0\"\nedition = \"2021\"\n";
const CARGO_LOCK: &str = "version = 4\n\n[[package]]\nname = \"a\"\nversion = \"1.0.0\"\n\n\
    [[package]]\nname = \"b\"\nversion = \"2.0.0\"\n";

/// The files of a Cargo workspace, with `replaced` in place of the default
/// content or in addition to it.
pub fn cargo<'a>(replaced: &[(&'a str, &'a str)]) -> Vec<(&'a str, &'a str)> {
    let mut files = std::collections::BTreeMap::from([
        ("Cargo.toml", CARGO_ROOT),
        ("Cargo.lock", CARGO_LOCK),
        ("crates/a/Cargo.toml", CARGO_A),
        ("crates/b/Cargo.toml", CARGO_B),
        ("crates/a/src/lib.rs", ""),
        ("crates/b/src/lib.rs", ""),
    ]);
    files.extend(replaced.iter().copied());
    files.into_iter().collect()
}

/// Bump, check that it succeeds, and return what it printed for the user.
pub fn bump(repo: &Path, args: &[&str]) -> String {
    String::from_utf8(bump_output(repo, args).stderr).unwrap()
}

/// Make npm ignore the configuration of the user and stay offline.
const NPM: [(&str, &str); 4] = [
    ("NPM_CONFIG_USERCONFIG", "/dev/null"),
    ("NPM_CONFIG_GLOBALCONFIG", "/dev/null/none"),
    ("NPM_CONFIG_UPDATE_NOTIFIER", "false"),
    ("NPM_CONFIG_OFFLINE", "true"),
];

/// Bump, check that it succeeds, and return the output.
pub fn bump_output(repo: &Path, args: &[&str]) -> std::process::Output {
    let output = Command::cargo_bin("git-std")
        .unwrap()
        .arg("bump")
        .args(args)
        .envs(NO_USER_CONFIG)
        .envs(NPM)
        .env("CARGO_NET_OFFLINE", "true")
        .current_dir(repo)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    output
}

/// The lines with a version in a file of the release commit.
pub fn versions(repo: &Path, file: &str) -> Vec<String> {
    git(repo, &["show", &format!("HEAD:{file}")])
        .lines()
        .filter(|line| line.contains("version") && !line.starts_with("version = 4"))
        .map(|line| line.trim().trim_end_matches(',').to_string())
        .collect()
}
