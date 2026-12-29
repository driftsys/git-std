//! Scheme and monorepo checks take precedence over semver option conflicts.

mod version_file_support;

use version_file_support::{repository, std_command};

#[track_caller]
fn refusal(config: &str, message: &str) {
    let repo = repository(&[(".git-std.toml", config), ("VERSION", "1.0.0\n")]);
    let output = std_command(
        repo.path(),
        &["bump", "--dry-run", "--release-as", "minor", "--prerelease"],
    );
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        format!("error: {message}\n")
    );
}

#[test]
fn patch_message() {
    refusal(
        "scheme = 'patch'",
        "--prerelease is not supported with scheme = \"patch\"",
    );
}

#[test]
fn calver_message() {
    refusal(
        "scheme = 'calver'",
        "--prerelease is not supported with scheme = \"calver\"",
    );
}

#[test]
fn monorepo_message() {
    refusal(
        "monorepo = true",
        "--prerelease is not supported when monorepo = true",
    );
}
