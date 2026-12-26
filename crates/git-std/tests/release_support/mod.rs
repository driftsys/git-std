//! Releases that `git std bump` makes, to tag them, and releases made by hand.
#![allow(dead_code)] // Each test file uses only a part.

use crate::tag_support::*;
use std::path::Path;
use std::process::Command;

/// A repository at 1.0.0 with `files`, its release tag, and one new commit.
pub fn project(config: &str, files: &[(&str, &str)]) -> tempfile::TempDir {
    let r = repo(config, "1.0.0\n", "chore: initial");
    for (name, content) in files {
        write(r.path(), name, content);
    }
    git(r.path(), &["add", "."]);
    git(
        r.path(),
        &["commit", "--allow-empty", "-m", "chore: add files"],
    );
    git(r.path(), &["tag", "v1.0.0"]);
    write(r.path(), "new", "new\n");
    commit_all(r.path(), "feat: add");
    r
}

pub fn write(root: &Path, name: &str, content: impl AsRef<[u8]>) {
    let path = root.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

pub fn commit_all(root: &Path, message: &str) {
    git(root, &["add", "."]);
    git(root, &["commit", "-m", message]);
}

pub fn bump(root: &Path, args: &[&str]) {
    let output = Command::new(env!("CARGO_BIN_EXE_git-std"))
        .current_dir(root)
        .arg("bump")
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
}

/// Make the release with a bump, and check that the tag command accepts it.
pub fn assert_bump_is_accepted(root: &Path, args: &[&str]) {
    bump(root, args);
    ok(tag(root, &["HEAD", "--dry-run"]));
}

/// A release commit made by hand, with the subject `subject`.
pub fn release(config: &str, files: &[(&str, &str)], subject: &str) -> tempfile::TempDir {
    let r = repo(config, "1.1.0\n", "chore: initial");
    for (name, content) in files {
        write(r.path(), name, content);
    }
    git(r.path(), &["add", "."]);
    git(r.path(), &["commit", "--allow-empty", "-m", subject]);
    r
}

/// The error of the tag command, which must refuse the release.
pub fn refusal(root: &Path) -> String {
    let output = tag(root, &["HEAD", "--dry-run"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    String::from_utf8(output.stderr).unwrap()
}

pub fn assert_accepted(root: &Path) {
    ok(tag(root, &["HEAD", "--dry-run"]));
}

/// Add an entry with `mode` to the index, without a file in the work tree, and
/// commit it as `subject`.
pub fn commit_entry(root: &Path, mode: &str, content: &[u8], name: &str, subject: &str) {
    let object = if mode == "160000" {
        git(root, &["rev-parse", "HEAD"])
    } else {
        let file = root.join(".git/entry");
        std::fs::write(&file, content).unwrap();
        git(root, &["hash-object", "-w", ".git/entry"])
    };
    let entry = format!("{mode},{object},{name}");
    git(root, &["update-index", "--add", "--cacheinfo", &entry]);
    git(root, &["commit", "-m", subject]);
}

/// Put `content` into the file `name` of the release commit, and return the
/// error of the tag command, which must refuse it.
pub fn refused_with(root: &Path, name: &str, content: &str) -> String {
    let previous = std::fs::read(root.join(name)).unwrap();
    write(root, name, content);
    git(root, &["commit", "--all", "--amend", "--no-edit"]);
    let output = tag(root, &["HEAD", "--dry-run"]);
    assert_eq!(output.status.code(), Some(1), "{name}: {output:?}");
    write(root, name, previous);
    git(root, &["commit", "--all", "--amend", "--no-edit"]);
    String::from_utf8(output.stderr).unwrap()
}

pub fn assert_mismatch(root: &Path, name: &str, content: &str) {
    let error = refused_with(root, name, content);
    assert!(error.contains("mismatch"), "{name}: {error}");
}
