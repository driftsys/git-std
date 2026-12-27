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
    assert!(message.contains("in the release commit,"), "{message}");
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
fn tag_refuses_a_value_of_the_wrong_type() {
    let root = release_with(|root| add_file(root, ".git-std.toml", b"strict = \"yes\"\n"));
    assert_refused(root.path(), "strict");
}

/// git-std 0.3.0 to 0.12.2 wrote this key with `bump --stable`. The file is in
/// the release commit and cannot be corrected there.
#[test]
fn tag_accepts_the_scheme_key_of_versioning_with_a_warning() {
    let config = b"[versioning]\nscheme = \"patch\"\n";
    let root = release_with(|root| add_file(root, ".git-std.toml", config));
    let json = ok(tag(root.path(), &["HEAD", "--dry-run", "--format", "json"]));
    let diagnostics = json["diagnostics"].as_array().unwrap();
    assert_eq!(diagnostics.len(), 1, "{json}");
    assert_eq!(diagnostics[0]["code"], "GITSTD-TAG-NOTE", "{json}");
    let message = diagnostics[0]["message"].as_str().unwrap();
    for part in [
        ".git-std.toml",
        "release commit",
        "versioning.scheme",
        "to the top of the file",
    ] {
        assert!(message.contains(part), "{part}: {message}");
    }
    // The file is used, so the note does not have the words of a refusal.
    assert!(!message.contains("invalid"), "{message}");

    let output = tag(root.path(), &["HEAD"]);
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(output.status.success(), "{stderr}");
    assert_eq!(stderr.matches("warning:").count(), 1, "{stderr}");
    assert!(stderr.contains("versioning.scheme"), "{stderr}");
    assert_eq!(git(root.path(), &["tag"]), "v1.0.0");
}

#[test]
fn tag_refuses_another_unknown_key_of_versioning() {
    let config = b"[versioning]\nscheme = \"patch\"\ntag_prefx = \"rel-\"\n";
    let root = release_with(|root| add_file(root, ".git-std.toml", config));
    assert_refused(root.path(), "unknown key versioning.tag_prefx");
    // The refusal lists every problem, also the key that alone does not stop.
    assert_refused(root.path(), "versioning.scheme has no effect");
}

#[test]
fn tag_says_that_the_refused_file_is_the_one_of_the_release_commit() {
    let root = release_with(|root| add_file(root, ".git-std.toml", b"strict = \"yes\"\n"));
    assert_refused(root.path(), "release commit");
}

#[test]
fn tag_refuses_an_unknown_key() {
    let root = release_with(|root| add_file(root, ".git-std.toml", b"tag_prefx = \"rel-\"\n"));
    assert_refused(root.path(), "tag_prefx");
}

#[test]
fn tag_accepts_the_schema_key_without_a_diagnostic() {
    let config = b"\"$schema\" = \"https://example.com/git-std.schema.json\"\n";
    let root = release_with(|root| add_file(root, ".git-std.toml", config));
    let json = ok(tag(root.path(), &["HEAD", "--format", "json"]));
    assert_eq!(json["diagnostics"], serde_json::json!([]), "{json}");
    assert_eq!(git(root.path(), &["tag"]), "v1.0.0");
}

#[test]
fn tag_does_not_read_the_file_of_the_work_tree() {
    let root = repo("", "1.0.0\n", "chore(release): 1.0.0");
    std::fs::write(root.path().join(".git-std.toml"), "[[broken\n").unwrap();
    ok(tag(root.path(), &["HEAD"]));
    assert_eq!(git(root.path(), &["tag"]), "v1.0.0");
}

/// git-std 0.13.0 and older versions warned about such a format and used `YYYY.MM.PATCH`.
#[test]
fn tag_refuses_a_calver_format_that_cannot_be_used() {
    let config = "scheme = \"calver\"\n[versioning]\ncalver_format = \"YYYY.MM.DD\"\n";
    let root = repo(config, "2026.12.0\n", "chore(release): 2026.12.0");

    let output = tag(root.path(), &["HEAD", "--dry-run"]);

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    let cause = "in the release commit, invalid .git-std.toml: \
                 versioning.calver_format \"YYYY.MM.DD\" cannot be used";
    assert!(stderr.contains(cause), "{stderr}");
    assert_eq!(git(root.path(), &["tag"]), "");
}
