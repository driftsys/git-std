//! With a `.git-std.toml` that cannot be used, `doctor` reports it and goes on,
//! and `hook list`, `hook run`, `bootstrap`, `lfs install`, `--completions` and
//! `--help` do not read it. Without the file, the defaults apply.

mod config_support;

use config_support::*;
use std::fs;

#[test]
fn no_file_means_the_defaults() {
    let dir = repository();
    for args in [
        &["lint", "feat: a"][..],
        &["commit", "--type", "feat", "--message", "a", "--dry-run"],
        &["changelog"],
        &["bump", "--dry-run"],
        &["version", "--next"],
        &["registry"],
        &["--context"],
    ] {
        let output = git_std(dir.path(), args);
        let stderr = text(&output.stderr);
        assert!(output.status.success(), "{args:?}: {stderr}");
        assert!(!stderr.contains(".git-std.toml"), "{args:?}: {stderr}");
    }

    // `registry` lists types only with `strict`, so read them from `--context`.
    let output = git_std(dir.path(), &["--context", "--format", "json"]);
    let context: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        context["commit_config"]["types"],
        serde_json::json!([
            "feat", "fix", "docs", "style", "refactor", "perf", "test", "chore", "ci", "build",
            "revert"
        ]),
        "{context}"
    );
}

#[test]
fn lint_of_a_message_file_works_outside_a_repository() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("message"), "feat: a\n").unwrap();
    let output = isolated(env!("CARGO_BIN_EXE_git-std"), dir.path())
        .env("GIT_CEILING_DIRECTORIES", dir.path().parent().unwrap())
        .args(["lint", "--file", "message"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
}

#[test]
fn commands_that_do_not_use_the_configuration_still_work() {
    for &state in STATES {
        let dir = repository();
        fs::create_dir(dir.path().join(".githooks")).unwrap();
        fs::write(dir.path().join(".githooks/pre-commit.hooks"), "").unwrap();
        if break_config(dir.path(), state).is_none() {
            continue;
        }
        for args in [
            &["--help"][..],
            &["--completions", "bash"],
            &["hook", "list"],
            &["hook", "run", "pre-commit"],
            &["bootstrap", "--dry-run"],
        ] {
            let output = git_std(dir.path(), args);
            assert!(output.status.success(), "{state:?} {args:?}: {output:?}");
        }
    }
}

#[test]
fn doctor_reports_the_file_and_shows_the_defaults() {
    let types = |stderr: &str| {
        let mut lines = stderr.lines().map(str::trim);
        lines
            .find(|line| line.starts_with("types"))
            .map(str::to_owned)
    };
    let without_file = types(&text(&git_std(repository().path(), &["doctor"]).stderr));
    assert!(without_file.is_some());
    for &state in STATES {
        let dir = repository();
        let root = dir.path();
        fs::create_dir(root.join(".githooks")).unwrap();
        git(root, &["config", "core.hooksPath", ".githooks"]);
        fs::write(root.join(".git-blame-ignore-revs"), "").unwrap();
        git(
            root,
            &["config", "blame.ignoreRevsFile", ".git-blame-ignore-revs"],
        );
        let file = root.join(".git-std.toml");
        fs::write(&file, "").unwrap();
        let valid = git_std(root, &["doctor"]);
        assert_eq!(valid.status.code(), Some(0), "{}", text(&valid.stderr));
        fs::remove_file(file).unwrap();
        let Some(cause) = break_config(dir.path(), state) else {
            continue;
        };
        let output = git_std(dir.path(), &["doctor"]);
        let stderr = text(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{state:?}: {stderr}");
        // The configuration rows name keys, so look for the cause in the hint.
        let hint = stderr
            .lines()
            .find(|line| line.trim_start().starts_with("hint:") && line.contains(".git-std.toml"));
        let hint = hint.unwrap_or_else(|| panic!("{state:?}: {stderr}"));
        let (_, reason) = hint.split_once(".git-std.toml").unwrap();
        assert!(reason.contains(&cause), "{state:?}: {cause}: {hint}");
        assert!(
            !stderr.contains(".git-std.toml not found"),
            "{state:?}: {stderr}"
        );
        assert_eq!(types(&stderr), without_file, "{state:?}");
    }
}

#[test]
fn init_keeps_a_file_that_is_not_valid_toml() {
    for args in [&["init"][..], &["init", "--refresh"]] {
        let dir = repository();
        fs::write(dir.path().join(".git-std.toml"), "[[broken\n").unwrap();
        let output = isolated(env!("CARGO_BIN_EXE_git-std"), dir.path())
            .env("GIT_STD_HOOKS_ENABLE", "none")
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "{args:?}: {output:?}");
        let content = fs::read_to_string(dir.path().join(".git-std.toml")).unwrap();
        assert_eq!(content, "[[broken\n", "{args:?}");
    }
}

#[cfg(unix)]
#[test]
fn lfs_install_does_not_use_the_configuration() {
    use std::os::unix::fs::PermissionsExt;

    for &state in STATES {
        let dir = repository();
        let bin = tempfile::tempdir().unwrap();
        let lfs = bin.path().join("git-lfs");
        fs::write(&lfs, "#!/bin/sh\nexit 0\n").unwrap();
        fs::set_permissions(&lfs, fs::Permissions::from_mode(0o755)).unwrap();
        let mut path = vec![bin.path().to_path_buf()];
        path.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));
        let path = std::env::join_paths(path).unwrap();
        let run = |args: &[&str]| {
            isolated(env!("CARGO_BIN_EXE_git-std"), dir.path())
                .env("PATH", &path)
                .env("GIT_STD_HOOKS_ENABLE", "none")
                .args(args)
                .output()
                .unwrap()
        };
        let init = run(&["init"]);
        assert!(init.status.success(), "{init:?}");
        fs::remove_file(dir.path().join(".git-std.toml")).unwrap();
        if break_config(dir.path(), state).is_none() {
            continue;
        }
        let output = run(&["lfs", "install"]);
        assert!(output.status.success(), "{state:?}: {output:?}");
    }
}

/// `--context` prints no update hint, with a valid file and with a broken one.
#[test]
fn context_prints_no_update_hint() {
    let config = tempfile::tempdir().unwrap();
    fs::create_dir(config.path().join("git-std")).unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    fs::write(
        config.path().join("git-std/update-check.json"),
        format!("{{\"latest_version\":\"99.0.0\",\"checked_at\":{now}}}"),
    )
    .unwrap();
    let dir = repository();
    let run = |args: &[&str]| {
        let output = isolated(env!("CARGO_BIN_EXE_git-std"), dir.path())
            .env_remove("GIT_STD_NO_UPDATE_CHECK")
            .env("XDG_CONFIG_HOME", config.path())
            .args(args)
            .output()
            .unwrap();
        text(&output.stderr)
    };
    // The cache gives a hint to the other commands.
    assert!(run(&["lint", "feat: a"]).contains("99.0.0"));
    assert!(!run(&["--context"]).contains("99.0.0"));

    fs::write(dir.path().join(".git-std.toml"), "[[broken\n").unwrap();
    assert!(run(&["lint", "feat: a"]).contains("99.0.0"));
    assert!(!run(&["--context"]).contains("99.0.0"));
    assert_eq!(run(&["--context", "--format", "json"]), "");
}
