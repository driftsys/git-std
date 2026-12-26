//! `git std commit --dry-run` prints the message and changes neither the commits
//! nor the index.

use std::path::Path;

/// No configuration of the user.
const GIT_ENVIRONMENT: [(&str, &str); 2] = [
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
];

/// Run a git command in `dir` and return its stdout.
fn git(dir: &Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .current_dir(dir)
        .args(args)
        .envs(GIT_ENVIRONMENT)
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap()
}

/// HEAD and the state of each file in the index and in the work tree.
fn state(dir: &Path) -> (String, String) {
    (
        git(dir, &["rev-parse", "HEAD"]),
        git(dir, &["status", "--porcelain"]),
    )
}

#[test]
fn dry_run_prints_message_and_changes_nothing() {
    let repo = tempfile::tempdir().unwrap();
    let dir = repo.path();
    git(dir, &["init", "-q"]);
    // Git also reads the ignore file of the user without a configuration.
    git(dir, &["config", "core.excludesFile", "/dev/null"]);
    git(dir, &["config", "user.name", "Test"]);
    git(dir, &["config", "user.email", "test@test.com"]);
    std::fs::write(dir.join("tracked.txt"), "old").unwrap();
    git(dir, &["add", "."]);
    git(dir, &["commit", "-q", "-m", "chore: init"]);
    // A staged file and an unstaged change, so that a real commit would succeed
    // with and without `--all`.
    std::fs::write(dir.join("staged.txt"), "new").unwrap();
    git(dir, &["add", "staged.txt"]);
    std::fs::write(dir.join("tracked.txt"), "changed").unwrap();
    let before = state(dir);
    assert_eq!(before.1, "A  staged.txt\n M tracked.txt\n");

    for all in [&[][..], &["--all"]] {
        let output = assert_cmd::Command::cargo_bin("git-std")
            .unwrap()
            .args(["commit", "--type", "feat", "--scope", "auth"])
            .args(["-m", "add login", "--body", "The body.", "--dry-run"])
            .args(all)
            .envs(GIT_ENVIRONMENT)
            .current_dir(dir)
            .output()
            .unwrap();

        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{all:?}: {stderr}");
        // A script can use the output as the message.
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert_eq!(stdout, "feat(auth): add login\n\nThe body.\n", "{all:?}");
        assert_eq!(stderr, "", "{all:?}");
        assert_eq!(state(dir), before, "{all:?}");
    }
}
