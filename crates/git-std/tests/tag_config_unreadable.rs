//! `git std tag` reads `.git-std.toml` from the target commit, and names it when
//! it refuses it.

mod tag_support;

use std::path::Path;
use tag_support::{git, ok, repo, tag};

/// A release commit in which `change` made the configuration.
fn release_with(change: impl FnOnce(&Path)) -> tempfile::TempDir {
    let root = repo("", "1.0.0\n", "chore(release): 1.0.0");
    std::fs::remove_file(root.path().join(".git-std.toml")).unwrap();
    git(root.path(), &["add", "-A"]);
    change(root.path());
    git(
        root.path(),
        &["commit", "--amend", "-qm", "chore(release): 1.0.0"],
    );
    root
}

fn assert_refused(root: &Path, cause: &str) {
    let output = tag(root, &["HEAD", "--format", "json"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let diagnostics = json["diagnostics"].as_array().unwrap();
    let error = diagnostics.last().unwrap();
    assert_eq!(error["code"], "GITSTD-TAG-REFUSED", "{error}");
    let message = error["message"].as_str().unwrap();
    assert!(
        message.contains(".git-std.toml") && message.contains(cause),
        "{cause}: {message}"
    );
    assert_eq!(git(root, &["tag"]), "");
}

fn add_file(root: &Path, path: &str, content: &[u8]) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
    git(root, &["add", "-A"]);
}

#[test]
fn tag_refuses_a_configuration_that_is_not_utf_8() {
    let root = release_with(|root| add_file(root, ".git-std.toml", b"# caf\xe9\n"));
    assert_refused(root.path(), "not valid UTF-8");
}

#[test]
fn tag_refuses_a_configuration_that_is_not_valid_toml() {
    let root = release_with(|root| add_file(root, ".git-std.toml", b"[[broken\n"));
    assert_refused(root.path(), "TOML parse error");
}

#[test]
fn tag_refuses_a_directory_as_configuration() {
    let root = release_with(|root| add_file(root, ".git-std.toml/x", b""));
    assert_refused(root.path(), "must be a regular file");
}

#[test]
fn tag_refuses_a_link_as_configuration() {
    let root = release_with(|root| {
        add_file(root, "target", b"nowhere");
        let blob = git(root, &["hash-object", "-w", "target"]);
        let entry = format!("120000,{blob},.git-std.toml");
        git(root, &["update-index", "--add", "--cacheinfo", &entry]);
    });
    assert_refused(root.path(), "must be a regular file");
}

#[test]
fn tag_does_not_read_the_file_of_the_work_tree() {
    let root = repo("", "1.0.0\n", "chore(release): 1.0.0");
    std::fs::write(root.path().join(".git-std.toml"), "[[broken\n").unwrap();
    ok(tag(root.path(), &["HEAD"]));
    assert_eq!(git(root.path(), &["tag"]), "v1.0.0");
}
