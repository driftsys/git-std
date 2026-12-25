//! `git std commit --dry-run` leaves the repository unchanged.

use std::path::Path;

use assert_cmd::Command;

/// Run a git command in `dir` and return its stdout.
fn git(dir: &Path, args: &[&str]) -> String {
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

#[test]
fn dry_run_prints_message_without_committing() {
    let repo = tempfile::tempdir().unwrap();
    let dir = repo.path();
    git(dir, &["init"]);
    git(dir, &["config", "user.name", "Test"]);
    git(dir, &["config", "user.email", "test@test.com"]);
    git(dir, &["commit", "--allow-empty", "-m", "chore: init"]);
    // A staged file, so that a real commit would succeed.
    std::fs::write(dir.join("hello.txt"), "hello").unwrap();
    git(dir, &["add", "hello.txt"]);
    let head = git(dir, &["rev-parse", "HEAD"]);

    let output = Command::cargo_bin("git-std")
        .unwrap()
        .args(["commit", "--type", "feat", "--scope", "auth"])
        .args(["-m", "add login", "--dry-run"])
        .current_dir(dir)
        .output()
        .unwrap();

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    assert!(stderr.contains("feat(auth): add login"), "{stderr}");
    assert_eq!(git(dir, &["rev-parse", "HEAD"]), head);
}
