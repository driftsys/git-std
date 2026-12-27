//! The warning about an unknown key goes to stderr. A reader of stderr that is gone must
//! not change the standard output or the exit code (#802).

mod config_support;

use std::process::{Output, Stdio};

use config_support::{isolated, repository, text};

/// Run `git std` with a stderr that nobody reads: each write to it fails.
fn with_closed_stderr(dir: &std::path::Path, args: &[&str]) -> Output {
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    isolated(env!("CARGO_BIN_EXE_git-std"), dir)
        .args(["--color", "never"])
        .args(args)
        .stderr(Stdio::from(writer))
        .stdout(Stdio::piped())
        .output()
        .unwrap()
}

fn with_unknown_key() -> tempfile::TempDir {
    let dir = repository();
    std::fs::write(dir.path().join(".git-std.toml"), "strictt = true\n").unwrap();
    dir
}

#[test]
fn version_prints_the_version() {
    let dir = with_unknown_key();
    let output = with_closed_stderr(dir.path(), &["version"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(text(&output.stdout), "1.0.0\n");
}

#[test]
fn lint_prints_its_json_document() {
    let dir = with_unknown_key();
    let args = ["lint", "--format", "json", "feat: a"];
    let output = with_closed_stderr(dir.path(), &args);
    assert_eq!(output.status.code(), Some(0));
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(json.is_object() || json.is_array(), "{json}");
}
