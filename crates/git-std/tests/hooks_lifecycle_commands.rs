//! What the hook commands say about the hooks that have no shim, and what the
//! help of `git std hook` shows.

use assert_cmd::Command;
use predicates::str::contains;

const LIFECYCLE_HOOKS: [&str; 4] = ["pre-bump", "post-version", "post-changelog", "post-bump"];

fn git_std(dir: &std::path::Path) -> Command {
    let mut command = Command::cargo_bin("git-std").unwrap();
    command.current_dir(dir).args(["--color", "never"]);
    command
}

/// A repository with a `.hooks` file for each lifecycle hook.
fn repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let status = std::process::Command::new("git")
        .current_dir(dir.path())
        .arg("init")
        .status()
        .unwrap();
    assert!(status.success());
    let hooks = dir.path().join(".githooks");
    std::fs::create_dir(&hooks).unwrap();
    for hook in LIFECYCLE_HOOKS {
        std::fs::write(hooks.join(format!("{hook}.hooks")), "! true\n").unwrap();
    }
    dir
}

/// Write the shim of the hook `pre-commit`.
fn write_shim(path: &std::path::Path) {
    let shim = "#!/bin/bash\nexec git std hook run pre-commit -- \"$@\"\n";
    std::fs::write(path, shim).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

#[test]
fn enable_and_disable_refuse_a_lifecycle_hook() {
    let dir = repo();
    for command in ["enable", "disable"] {
        for hook in LIFECYCLE_HOOKS {
            git_std(dir.path())
                .args(["hook", command, hook])
                .assert()
                .code(1)
                .stderr(contains(format!(
                    "{hook} has no shim to enable or disable: git std bump runs it when \
                     .githooks/{hook}.hooks exists"
                )));
        }
    }
}

#[test]
fn enable_and_disable_refuse_the_bootstrap_hook() {
    let dir = repo();
    for command in ["enable", "disable"] {
        git_std(dir.path())
            .args(["hook", command, "bootstrap"])
            .assert()
            .code(1)
            .stderr(contains(
                "bootstrap has no shim to enable or disable: git std bootstrap runs it when \
                 .githooks/bootstrap.hooks exists",
            ));
    }
}

#[test]
fn doctor_does_not_show_a_lifecycle_hook_as_disabled() {
    let dir = repo();
    let output = git_std(dir.path()).arg("doctor").output().unwrap();
    let text = String::from_utf8_lossy(&output.stderr);
    for hook in LIFECYCLE_HOOKS {
        assert!(text.lines().any(|line| line.trim() == hook), "{text}");
    }

    let hooks = dir.path().join(".githooks");
    std::fs::write(hooks.join("pre-commit.hooks"), "! true\n").unwrap();
    write_shim(&hooks.join("pre-commit"));
    std::fs::write(hooks.join("commit-msg.hooks"), "! true\n").unwrap();
    let output = git_std(dir.path())
        .args(["doctor", "--format", "json"])
        .output()
        .unwrap();
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let entries = json["sections"]["hooks"].as_array().unwrap();
    assert_eq!(entries.len(), LIFECYCLE_HOOKS.len() + 2, "{json}");
    for entry in entries {
        let is_enabled = entry["name"] != "commit-msg";
        assert_eq!(entry["enabled"], is_enabled, "{entry}");
    }
}

#[test]
fn a_git_hook_can_be_disabled_and_enabled() {
    let dir = repo();
    let hooks = dir.path().join(".githooks");
    std::fs::write(hooks.join("pre-commit.hooks"), "! true\n").unwrap();
    write_shim(&hooks.join("pre-commit"));
    // git-std does not manage this hook.
    std::fs::write(hooks.join("pre-rebase"), "script").unwrap();
    for (command, present, absent) in [
        ("disable", "pre-commit.off", "pre-commit"),
        ("enable", "pre-commit", "pre-commit.off"),
    ] {
        git_std(dir.path())
            .args(["hook", command, "pre-commit"])
            .assert()
            .success();
        assert!(hooks.join(present).exists(), "{command}");
        assert!(!hooks.join(absent).exists(), "{command}");
        git_std(dir.path())
            .args(["hook", command, "pre-rebase"])
            .assert()
            .code(1)
            .stderr(contains("unknown hook 'pre-rebase'"));
        assert!(hooks.join("pre-rebase").exists(), "{command}");
    }
}

#[test]
fn list_shows_only_git_hooks() {
    let dir = repo();
    let hooks = dir.path().join(".githooks");
    std::fs::write(hooks.join("bootstrap.hooks"), "! true\n").unwrap();
    let output = git_std(dir.path())
        .args(["hook", "list", "--format", "json"])
        .output()
        .unwrap();
    let text = git_std(dir.path()).args(["hook", "list"]).output().unwrap();
    let all = [output.stdout, text.stdout, text.stderr].concat();
    let all = String::from_utf8(all).unwrap();
    assert!(all.contains("post-merge"), "{all}");
    for hook in LIFECYCLE_HOOKS.into_iter().chain(["bootstrap"]) {
        assert!(!all.contains(hook), "{hook}: {all}");
    }
}

/// Lines that the help of `git std hook` shows one per line.
const HELP_LINES: [&str; 7] = [
    "!  required   — run the command; abort the hook on non-zero exit",
    "?  advisory   — run the command; warn on failure, never abort",
    "~ cargo fmt   *.rs",
    "~ cargo fmt",
    "~ npx prettier --write --ignore-unknown --no-error-on-unmatched-pattern -- \"$@\"   *.{js,ts,json}",
    "! cargo clippy --workspace -- -D warnings",
    "! [delete] ./scripts/check-ref-policy.sh",
];

#[test]
fn hook_help_keeps_line_breaks() {
    let dir = tempfile::tempdir().unwrap();
    let output = git_std(dir.path())
        .args(["hook", "--help"])
        .output()
        .unwrap();
    let help = String::from_utf8_lossy(&output.stdout);
    for expected in HELP_LINES {
        assert!(help.lines().any(|line| line.trim() == expected), "{help}");
    }
    assert!(!help.contains("cargo fmt -- "), "{help}");
}

/// A line of a man page source that starts with a space starts a new line in the
/// rendered page.
#[test]
fn hook_man_page_keeps_line_breaks() {
    let page = std::path::Path::new(env!("OUT_DIR")).join("man/git-std-hook.1");
    let page = std::fs::read_to_string(page).unwrap().replace("\\-", "-");
    for expected in HELP_LINES {
        assert!(
            page.lines()
                .any(|line| line.starts_with(' ') && line.trim() == expected),
            "{expected}: {page}"
        );
    }
}

#[test]
fn hook_help_states_when_bump_hooks_run_and_what_formatters_change() {
    let dir = tempfile::tempdir().unwrap();
    let output = git_std(dir.path())
        .args(["hook", "--help"])
        .output()
        .unwrap();
    let help = String::from_utf8_lossy(&output.stdout);
    let help = help.split_whitespace().collect::<Vec<_>>().join(" ");
    for statement in [
        "pre-bump runs after the new version is computed, before version files change",
        "cargo fmt is not limited to the staged files",
        "It does not format files outside the workspace",
        "Prettier gets every staged file and formats each one that it knows",
        "post-bump runs after the release commit, and after the tag and the push when \
         the bump makes them (not with --no-commit or --dry-run)",
    ] {
        assert!(help.contains(statement), "{statement}: {help}");
    }
}

#[test]
fn hook_run_help_states_how_it_treats_lifecycle_hooks() {
    let dir = tempfile::tempdir().unwrap();
    let output = git_std(dir.path())
        .args(["hook", "run", "--help"])
        .output()
        .unwrap();
    let help = String::from_utf8_lossy(&output.stdout);
    let help = help.split_whitespace().collect::<Vec<_>>().join(" ");
    let statement = "Unlike a bump, it does not stop a lifecycle hook at a failing command \
                     without a prefix; a failing `!` or `~` command still stops it.";
    assert!(help.contains(statement), "{help}");
}
