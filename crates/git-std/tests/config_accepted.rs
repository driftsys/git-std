//! Files that the check of `.git-std.toml` must accept without a message: a
//! file with the `$schema` key, the file that `init` writes, and the file that
//! `bump --stable` writes to the stable branch.

mod config_support;

use config_support::*;
use std::fs;

/// `lint` reads the configuration of `dir` without an error or a warning.
fn assert_accepted(dir: &std::path::Path) {
    let output = git_std(dir, &["lint", "feat: a"]);
    let stderr = text(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    assert!(!stderr.contains(".git-std.toml"), "{stderr}");
    assert!(!stderr.contains("warning:"), "{stderr}");
}

#[test]
fn the_schema_key_is_accepted() {
    let dir = repository();
    let config = "\"$schema\" = \"https://example.com/git-std.schema.json\"\nstrict = true\n";
    fs::write(dir.path().join(".git-std.toml"), config).unwrap();
    assert_accepted(dir.path());
    let output = git_std(dir.path(), &["bump", "--dry-run"]);
    assert!(output.status.success(), "{output:?}");
}

#[test]
fn the_file_that_init_writes_is_accepted() {
    let dir = repository();
    let output = isolated(env!("CARGO_BIN_EXE_git-std"), dir.path())
        .env("GIT_STD_HOOKS_ENABLE", "none")
        .args(["init"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(dir.path().join(".git-std.toml").is_file());
    assert_accepted(dir.path());
    let output = git_std(dir.path(), &["bump", "--dry-run"]);
    assert!(output.status.success(), "{output:?}");
}

#[test]
fn the_file_of_the_stable_branch_is_accepted() {
    let dir = repository();
    let config = "strict = true\n\n[versioning]\ntag_prefix = \"v\"\n";
    fs::write(dir.path().join(".git-std.toml"), config).unwrap();
    git(dir.path(), &["add", "-A"]);
    git(dir.path(), &["commit", "-qm", "chore: config"]);
    let output = git_std(dir.path(), &["bump", "--stable", "--yes"]);
    assert!(output.status.success(), "{output:?}");
    git(dir.path(), &["checkout", "-q", "stable-v1.0"]);
    let content = fs::read_to_string(dir.path().join(".git-std.toml")).unwrap();
    assert!(content.contains("scheme = \"patch\""), "{content}");
    assert_accepted(dir.path());
    let output = git_std(dir.path(), &["bump", "--dry-run"]);
    assert!(output.status.success(), "{output:?}");
}
