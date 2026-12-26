//! The hint of a failed hook that tells how to skip it names a command that
//! exists.

use assert_cmd::Command;

/// Run a failing `hook` by hand and return standard error.
fn failed_hook_output(hook: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let status = std::process::Command::new("git")
        .current_dir(dir.path())
        .arg("init")
        .status()
        .unwrap();
    assert!(status.success());
    let hooks = dir.path().join(".githooks");
    std::fs::create_dir(&hooks).unwrap();
    std::fs::write(hooks.join(format!("{hook}.hooks")), "! false\n").unwrap();

    let assert = Command::cargo_bin("git-std")
        .unwrap()
        .current_dir(dir.path())
        .env_remove("GIT_STD_SKIP_HOOKS")
        .args(["--color", "never", "hook", "run", hook])
        .write_stdin("")
        .assert()
        .code(1);
    String::from_utf8_lossy(&assert.get_output().stderr).into_owned()
}

#[test]
fn skip_hint_names_the_command_that_skips_the_hook() {
    for (hook, command) in [
        ("pre-commit", "git commit --no-verify"),
        ("commit-msg", "git commit --no-verify"),
        ("pre-push", "add --no-verify to the git push command"),
        ("prepare-commit-msg", "GIT_STD_SKIP_HOOKS=1 git commit"),
        ("post-commit", "GIT_STD_SKIP_HOOKS=1 git commit"),
        ("post-merge", "GIT_STD_SKIP_HOOKS=1 git merge"),
        ("bootstrap", "GIT_STD_SKIP_HOOKS=1 git std bootstrap"),
        ("pre-bump", "GIT_STD_SKIP_HOOKS=1 git std bump"),
        ("post-version", "GIT_STD_SKIP_HOOKS=1 git std bump"),
        ("post-changelog", "GIT_STD_SKIP_HOOKS=1 git std bump"),
        ("post-bump", "GIT_STD_SKIP_HOOKS=1 git std bump"),
    ] {
        let output = failed_hook_output(hook);
        let expected = format!("to skip this hook:    {command}");
        assert!(
            output.lines().any(|line| line.ends_with(&expected)),
            "{hook}: {output}"
        );
    }
}

#[test]
fn another_hook_has_no_hint_to_skip_it() {
    let output = failed_hook_output("pre-rebase");
    assert!(!output.contains("to skip this hook"), "{output}");
    assert!(output.contains("GIT_STD_SKIP_HOOKS=1 git ..."), "{output}");
}

#[test]
fn the_command_in_the_hint_skips_the_bootstrap_hook() {
    let dir = tempfile::tempdir().unwrap();
    let status = std::process::Command::new("git")
        .current_dir(dir.path())
        .args(["init", "-q"])
        .status()
        .unwrap();
    assert!(status.success());
    let hooks = dir.path().join(".githooks");
    std::fs::create_dir(&hooks).unwrap();
    std::fs::write(hooks.join("bootstrap.hooks"), "! false\n").unwrap();
    for (skip, code) in [("", 1), ("1", 0)] {
        Command::cargo_bin("git-std")
            .unwrap()
            .current_dir(dir.path())
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_STD_SKIP_HOOKS", skip)
            .arg("bootstrap")
            .assert()
            .code(code);
    }
}
