//! Tests for `run_interactive` (amend, staging, dry run) and for committing in a temporary repository.

use crate::cli::commit::{CommitOptions, run_interactive};
use crate::config::{ProjectConfig, ScopesConfig};

/// Helper: create a temp repo with one committed file.
fn init_test_repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    git(p, &["init"]);
    git(p, &["config", "user.name", "Test"]);
    git(p, &["config", "user.email", "test@test.com"]);

    std::fs::write(p.join("hello.txt"), "hello").unwrap();
    git(p, &["add", "hello.txt"]);
    git(p, &["commit", "-m", "feat: initial commit"]);

    dir
}

fn git(dir: &std::path::Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn head_message(dir: &std::path::Path) -> String {
    git(dir, &["log", "-1", "--format=%s"])
}

#[test]
fn create_commit_writes_to_repo() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    git(p, &["init"]);
    git(p, &["config", "user.name", "Test"]);
    git(p, &["config", "user.email", "test@test.com"]);

    std::fs::write(p.join("hello.txt"), "hello").unwrap();
    git(p, &["add", "hello.txt"]);
    git(p, &["commit", "-m", "feat: initial commit"]);

    assert_eq!(head_message(p), "feat: initial commit");
}

#[test]
fn amend_commit_updates_message() {
    let dir = init_test_repo();
    let p = dir.path();

    let flags = crate::git::CommitFlags {
        amend: true,
        ..Default::default()
    };
    crate::git::commit_with_flags(p, "fix: amended commit", &flags).unwrap();
    assert_eq!(head_message(p), "fix: amended commit");
}

#[test]
fn stage_tracked_modified_adds_changes() {
    let dir = init_test_repo();
    let p = dir.path();

    // Modify the tracked file (without staging).
    std::fs::write(p.join("hello.txt"), "modified").unwrap();

    // stage_tracked_modified should pick it up.
    crate::git::stage_tracked_modified(p).unwrap();

    // Verify it's staged by committing and checking the content.
    git(p, &["commit", "-m", "chore: update"]);
    let content = git(p, &["show", "HEAD:hello.txt"]);
    assert_eq!(content, "modified");
}

#[test]
fn dry_run_prints_message_without_committing() {
    let config = ProjectConfig {
        types: vec!["feat".into()],
        scopes: ScopesConfig::None,
        strict: false,
        ..Default::default()
    };
    let opts = CommitOptions {
        commit_type: Some("feat".into()),
        scope: Some("auth".into()),
        message: Some("add login".into()),
        body: None,
        breaking: None,
        dry_run: true,
        amend: false,
        allow_empty: false,
        sign: false,
        all: false,
        footer: vec![],
        signoff: false,
    };
    // dry_run returns 0 and doesn't try to open a repo.
    let code = run_interactive(&config, &opts);
    assert_eq!(code, 0);
}
