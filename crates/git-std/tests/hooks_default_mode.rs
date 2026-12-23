//! The mode of hook commands without a prefix, and what the help says of it.

use assert_cmd::Command;

/// Run a hook whose first command fails, and tell whether the second ran.
fn second_command_runs(hook: &str) -> bool {
    let repo = tempfile::tempdir().unwrap();
    let path = repo.path();
    let status = std::process::Command::new("git")
        .args(["init", "--quiet"])
        .current_dir(path)
        .status()
        .unwrap();
    assert!(status.success());
    std::fs::create_dir(path.join(".githooks")).unwrap();
    std::fs::write(
        path.join(format!(".githooks/{hook}.hooks")),
        "false\necho second > second.out\n",
    )
    .unwrap();

    Command::cargo_bin("git-std")
        .unwrap()
        .args(["hook", "run", hook])
        .current_dir(path)
        .write_stdin("")
        .assert()
        .code(1);

    path.join("second.out").exists()
}

#[test]
fn hook_help_states_the_default_mode_of_each_hook() {
    for hook in ["pre-push", "commit-msg"] {
        assert!(!second_command_runs(hook), "{hook} must stop");
    }
    for hook in ["pre-commit", "post-merge", "bootstrap", "pre-bump"] {
        assert!(second_command_runs(hook), "{hook} must run all commands");
    }

    let output = Command::cargo_bin("git-std")
        .unwrap()
        .args(["hook", "--help"])
        .output()
        .unwrap();
    let help = String::from_utf8_lossy(&output.stdout)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let statement = "Lines without a prefix use the hook's default mode: pre-push and commit-msg \
                     stop at the first failure, and all other hooks run every command and then \
                     fail if one of them failed.";
    assert!(help.contains(statement), "{help}");
}
