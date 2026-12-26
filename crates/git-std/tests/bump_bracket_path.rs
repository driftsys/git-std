//! A repository whose path has `[`, which is a part of the syntax of a glob pattern.

use std::path::Path;

use assert_cmd::Command;

const ROOT: &str = "[workspace]\nmembers = [\"crates/a\"]\nresolver = \"2\"\n\n\
    [workspace.package]\nversion = \"1.0.0\"\n";
const A: &str = "[package]\nname = \"a\"\nversion = \"1.0.0\"\nedition = \"2021\"\n";

fn git(path: &Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .current_dir(path)
        .output()
        .unwrap();
    assert!(output.status.success(), "{args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap()
}

/// Create a repository in `path` with `files`, a release tag and one new feature.
fn repository(path: &Path, files: &[(&str, &str)]) {
    let write = |name: &str, content: &str| {
        let file = path.join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, content).unwrap();
    };
    std::fs::create_dir_all(path).unwrap();
    git(path, &["init", "--quiet", "--initial-branch=main"]);
    git(path, &["config", "user.name", "Test"]);
    git(path, &["config", "user.email", "test@test.com"]);
    git(path, &["config", "core.excludesFile", "/dev/null"]);
    for (name, content) in files {
        write(name, content);
    }
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", "chore: initialize"]);
    git(path, &["tag", "v1.0.0"]);
    write("crates/a/change", "new\n");
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", "feat: add"]);
}

fn bump(repo: &Path) {
    let output = Command::cargo_bin("git-std")
        .unwrap()
        .arg("bump")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("CARGO_NET_OFFLINE", "true")
        .current_dir(repo)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{output:?}");
}

/// The files of a workspace, with an entry for several files.
fn workspace() -> [(&'static str, &'static str); 5] {
    [
        (
            ".git-std.toml",
            "[[version_files]]\npath = \"docs/*.txt\"\nregex = 'version (\\S+)'\n",
        ),
        ("Cargo.toml", ROOT),
        ("crates/a/Cargo.toml", A),
        ("crates/a/src/lib.rs", ""),
        ("docs/a.txt", "version 1.0.0\n"),
    ]
}

fn assert_released(repo: &Path) {
    let member = git(repo, &["show", "HEAD:crates/a/Cargo.toml"]);
    assert!(member.contains("version = \"1.1.0\""), "{member}");
    let listed = git(repo, &["show", "HEAD:docs/a.txt"]);
    assert_eq!(listed, "version 1.1.0\n");
    assert_eq!(
        git(repo, &["status", "--porcelain", "--untracked-files=no"]),
        ""
    );
}

#[test]
fn a_bump_updates_members_and_patterns() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("[work] repo");
    repository(&repo, &workspace());

    bump(&repo);

    assert_released(&repo);
}

/// As a pattern, `app[1]` matches the directory `app1`.
#[test]
fn a_bump_does_not_change_a_neighbouring_repository() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("app[1]");
    let neighbour = dir.path().join("app1");
    repository(&repo, &workspace());
    repository(&neighbour, &workspace());

    bump(&repo);

    assert_released(&repo);
    assert_eq!(git(&neighbour, &["status", "--porcelain"]), "");
}
