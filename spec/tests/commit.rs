#[path = "../support/text.rs"]
mod text;

use snapbox::cmd::Command;
use text::assert_text;

#[test]
fn commit_allow_empty_dry_run() {
    assert_text(Command::cargo_bin("git-std").args([
        "commit",
        "--dry-run",
        "--type",
        "fix",
        "--scope",
        "deps",
        "-m",
        "update libssl",
        "--allow-empty",
    ]))
    .success()
    .stdout_eq(snapbox::file!["cmd/commit/allow_empty_dry_run.stdout"])
    .stderr_eq(snapbox::file!["cmd/commit/allow_empty_dry_run.stderr"]);
}

#[test]
fn commit_body_dry_run() {
    assert_text(Command::cargo_bin("git-std").args([
        "commit",
        "--dry-run",
        "--type",
        "feat",
        "-m",
        "add PKCE",
        "--body",
        "Full PKCE flow for OAuth2.",
    ]))
    .success();
}

#[test]
fn commit_combined_flags_dry_run() {
    assert_text(Command::cargo_bin("git-std").args([
        "commit",
        "--dry-run",
        "--type",
        "feat",
        "--scope",
        "auth",
        "-m",
        "add login",
    ]))
    .success()
    .stdout_eq(snapbox::file!["cmd/commit/combined_flags_dry_run.stdout"])
    .stderr_eq(snapbox::file!["cmd/commit/combined_flags_dry_run.stderr"]);
}

#[test]
fn commit_dry_run() {
    assert_text(Command::cargo_bin("git-std").args([
        "commit",
        "--dry-run",
        "--type",
        "feat",
        "-m",
        "add login",
    ]))
    .success()
    .stdout_eq(snapbox::file!["cmd/commit/dry_run.stdout"])
    .stderr_eq(snapbox::file!["cmd/commit/dry_run.stderr"]);
}

#[test]
fn commit_type_scope_message() {
    assert_text(Command::cargo_bin("git-std").args([
        "commit",
        "--dry-run",
        "--type",
        "fix",
        "--scope",
        "auth",
        "-m",
        "handle timeout",
    ]))
    .success()
    .stdout_eq(snapbox::file!["cmd/commit/type_scope_message.stdout"])
    .stderr_eq(snapbox::file!["cmd/commit/type_scope_message.stderr"]);
}
