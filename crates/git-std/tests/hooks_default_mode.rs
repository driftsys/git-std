//! The mode of hook commands without a prefix, and what the help says of it.

use std::path::Path;

use assert_cmd::Command;

/// Make Git ignore the configuration of the user and of the system.
const NO_USER_CONFIG: [(&str, &str); 2] = [
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
];

fn git(path: &Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .args(args)
        .envs(NO_USER_CONFIG)
        .current_dir(path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

/// Create a repository that is ready for a bump, with the given hook.
fn repo_with_hook(hook: &str, commands: &str) -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    let path = repo.path();
    git(path, &["init", "--quiet", "--initial-branch=main"]);
    git(path, &["config", "user.name", "Test"]);
    git(path, &["config", "user.email", "test@test.com"]);
    std::fs::create_dir(path.join(".githooks")).unwrap();
    std::fs::write(path.join(format!(".githooks/{hook}.hooks")), commands).unwrap();
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", "chore: initialize"]);
    git(path, &["tag", "v1.0.0"]);
    git(
        path,
        &["commit", "--quiet", "--allow-empty", "-m", "feat: add"],
    );
    repo
}

/// Run git-std with a hook whose first command fails, and tell whether the
/// second command of the hook ran.
fn second_command_runs(hook: &str, args: &[&str]) -> bool {
    let repo = repo_with_hook(hook, "false\necho second > second.out\n");
    Command::cargo_bin("git-std")
        .unwrap()
        .args(args)
        .envs(NO_USER_CONFIG)
        .current_dir(repo.path())
        .write_stdin("")
        .assert()
        .code(1)
        .stderr(predicates::str::contains("false (exit 1)"));
    repo.path().join("second.out").exists()
}

#[test]
fn pre_push_and_commit_msg_stop_at_the_first_failure() {
    for hook in ["pre-push", "commit-msg"] {
        assert!(!second_command_runs(hook, &["hook", "run", hook]), "{hook}");
    }
}

#[test]
fn lifecycle_hooks_stop_at_the_first_failure_during_a_bump() {
    for hook in ["pre-bump", "post-version", "post-changelog", "post-bump"] {
        assert!(!second_command_runs(hook, &["bump"]), "{hook}");
    }
}

/// During a bump, a hook continues after a command that passes or is advisory,
/// and stops at the first other failure, in text and in JSON mode.
#[test]
fn a_bump_stops_at_the_first_failure_that_is_not_advisory() {
    for prefix in ["", "! ", "~ "] {
        for format in ["text", "json"] {
            let case = format!("prefix {prefix:?}, format {format}");
            let commands = format!(
                "true\n? false\necho reached > reached.out\n{prefix}false\necho second > second.out\n"
            );
            let repo = repo_with_hook("pre-bump", &commands);

            let output = Command::cargo_bin("git-std")
                .unwrap()
                .args(["bump", "--format", format])
                .envs(NO_USER_CONFIG)
                .current_dir(repo.path())
                .output()
                .unwrap();

            let stdout = String::from_utf8_lossy(&output.stdout);
            if format == "json" {
                assert_eq!(output.status.code(), Some(2), "{case}: {stdout}");
                assert!(stdout.contains("GITSTD-LIFECYCLE-HOOK"), "{case}: {stdout}");
            } else {
                assert_eq!(output.status.code(), Some(1), "{case}: {stdout}");
            }
            assert!(repo.path().join("reached.out").exists(), "{case}");
            assert!(!repo.path().join("second.out").exists(), "{case}");
            assert_eq!(git(repo.path(), &["tag", "--list"]), "v1.0.0\n", "{case}");
        }
    }
}

#[test]
fn other_hooks_run_every_command() {
    for hook in [
        "pre-commit",
        "post-commit",
        "prepare-commit-msg",
        "post-merge",
    ] {
        assert!(second_command_runs(hook, &["hook", "run", hook]), "{hook}");
    }
    assert!(second_command_runs("bootstrap", &["bootstrap"]));
}

/// Only `git std bump` stops a lifecycle hook at the first failure.
#[test]
fn hook_run_runs_every_command_of_a_lifecycle_hook() {
    for hook in ["pre-bump", "post-version", "post-changelog", "post-bump"] {
        assert!(second_command_runs(hook, &["hook", "run", hook]), "{hook}");
    }
}

#[test]
fn hook_help_states_the_default_mode() {
    let output = Command::cargo_bin("git-std")
        .unwrap()
        .args(["hook", "--help"])
        .output()
        .unwrap();
    let help = String::from_utf8_lossy(&output.stdout)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let statement = "Lines without a prefix use the hook's default mode: pre-push, commit-msg \
                     and, during `git std bump`, the bump lifecycle hooks stop at the first \
                     failure. All other hooks run every command and then fail if one of them \
                     failed.";
    assert!(help.contains(statement), "{help}");
    assert_eq!(help.matches("default mode").count(), 1, "{help}");
}
