//! A release for which no file changes.

use std::path::Path;

use assert_cmd::Command;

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

/// Create a repository with `files`, the release `v3.0.0` and one new feature.
fn repository(files: &[(&str, &str)]) -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    let path = repo.path();
    git(path, &["init", "--quiet", "--initial-branch=main"]);
    git(path, &["config", "user.name", "Test"]);
    git(path, &["config", "user.email", "test@test.com"]);
    git(path, &["config", "core.excludesFile", "/dev/null"]);
    for (name, content) in files {
        std::fs::create_dir_all(path.join(name).parent().unwrap()).unwrap();
        std::fs::write(path.join(name), content).unwrap();
    }
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", "chore: initialize"]);
    git(path, &["tag", "v3.0.0"]);
    std::fs::write(path.join("change"), "new\n").unwrap();
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", "feat: add"]);
    repo
}

/// Bump, check that it succeeds, and return what it printed for the user.
fn bump(repo: &Path, args: &[&str]) -> String {
    let output = Command::cargo_bin("git-std")
        .unwrap()
        .arg("bump")
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .current_dir(repo)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    String::from_utf8(output.stderr).unwrap()
}

/// Check that HEAD is the release commit `message`, without a changed file.
fn assert_empty_release(repo: &Path, message: &str, tag: &str) {
    assert_eq!(
        git(repo, &["show", "--name-only", "--format=%s", "HEAD"]).trim(),
        message
    );
    assert_eq!(
        git(repo, &["rev-parse", &format!("{tag}^{{commit}}")]),
        git(repo, &["rev-parse", "HEAD"])
    );
    assert_eq!(git(repo, &["status", "--porcelain"]), "");
}

#[test]
fn a_bump_creates_an_empty_release_commit() {
    let repo = repository(&[(".git-std.toml", "")]);
    let path = repo.path();

    let planned = bump(path, &["--skip-changelog", "--dry-run"]);
    assert!(planned.contains("chore(release): 3.1.0"), "{planned}");
    bump(path, &["--skip-changelog"]);

    assert_empty_release(path, "chore(release): 3.1.0", "v3.1.0");
}

/// Only an entry of a package lists the `VERSION` file of the root, so the release of
/// the root does not change it.
#[test]
fn a_monorepo_bump_creates_an_empty_release_commit() {
    let config = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"crates/a\"\n\
        [[packages.version_files]]\npath = \"../../VERSION\"\nregex = '(\\S+)'\n";
    let files = [
        (".git-std.toml", config),
        ("VERSION", "3.0.0\n"),
        ("crates/a/README.md", "a\n"),
    ];
    let repo = repository(&files);
    let path = repo.path();

    bump(path, &["--skip-changelog"]);

    assert_empty_release(path, "chore(release): v3.1.0", "v3.1.0");
}
