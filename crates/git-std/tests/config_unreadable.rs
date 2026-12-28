//! A `.git-std.toml` that exists and cannot be read or parsed, or that has a
//! value that cannot be used, stops `lint`, `commit`, `bump`, `changelog`,
//! `version`, `registry` and `--context`. `doctor` goes on, see
//! `config_unreadable_goes_on.rs`. For an unknown key, see `config_unknown_key.rs`. For `git std tag`, which reads
//! the file of the target commit, see `tag_config_unreadable.rs`.

mod config_support;

use config_support::*;

/// Only the diagnostic line can establish why the configuration failed.
fn assert_cause(output: &str, state: Broken, cause: &str) {
    let reason = output
        .lines()
        .find_map(|line| line.split_once(".git-std.toml: "));
    let (_, reason) = reason.unwrap_or_else(|| panic!("{state:?}: {output}"));
    assert!(reason.contains(cause), "{state:?}: {cause}: {reason}");
}

/// `args` stops with `code`, and reports the file once.
fn assert_stops(args: &[&str], code: i32) {
    for &state in STATES {
        let dir = repository();
        let Some(cause) = break_config(dir.path(), state) else {
            continue;
        };
        let output = git_std(dir.path(), args);
        let stderr = text(&output.stderr);
        assert_eq!(
            output.status.code(),
            Some(code),
            "{state:?} {args:?}: {stderr}"
        );
        assert_eq!(
            stderr.matches("error:").count(),
            1,
            "{state:?} {args:?}: {stderr}"
        );
        assert_cause(&stderr, state, &cause);
        assert!(!stderr.contains("warning:"), "{state:?} {args:?}: {stderr}");
        assert_eq!(text(&output.stdout), "", "{state:?} {args:?}");
    }
}

/// `args` stops with exit code 2 and writes one JSON document that names the file.
fn assert_stops_in_json(args: &[&str]) {
    for &state in STATES {
        let dir = repository();
        let Some(cause) = break_config(dir.path(), state) else {
            continue;
        };
        let output = git_std(dir.path(), args);
        assert_eq!(output.status.code(), Some(2), "{state:?} {args:?}");
        let json: serde_json::Value = serde_json::from_slice(&output.stdout)
            .unwrap_or_else(|e| panic!("{state:?} {args:?}: {e}: {output:?}"));
        let diagnostic = &json["diagnostics"][0];
        assert_eq!(diagnostic["code"], "GITSTD-IO-READ", "{state:?} {args:?}");
        let message = diagnostic["message"].as_str().unwrap();
        assert_cause(message, state, &cause);
        assert_eq!(text(&output.stderr), "", "{state:?} {args:?}");
    }
}

#[test]
fn lint_stops() {
    assert_stops(&["lint", "feat: a"], 2);
}

#[test]
fn commit_stops() {
    assert_stops(
        &["commit", "--type", "feat", "--message", "a", "--dry-run"],
        1,
    );
}

#[test]
fn changelog_stops() {
    assert_stops(&["changelog"], 1);
}

#[test]
fn bump_stops() {
    assert_stops(&["bump", "--dry-run"], 2);
}

#[test]
fn bump_stable_stops() {
    assert_stops(&["bump", "--stable", "--dry-run"], 2);
}

#[test]
fn version_stops() {
    assert_stops(&["version", "--next"], 1);
}

#[test]
fn registry_stops() {
    assert_stops(&["registry", "--format", "text"], 2);
}

#[test]
fn context_stops() {
    assert_stops(&["--context"], 2);
}

#[test]
fn lint_reports_in_json() {
    assert_stops_in_json(&["lint", "feat: a", "--format", "json"]);
}

#[test]
fn bump_reports_in_json() {
    assert_stops_in_json(&["bump", "--dry-run", "--format", "json"]);
}

#[test]
fn version_reports_in_json() {
    assert_stops_in_json(&["version", "--format", "json"]);
}

#[test]
fn registry_reports_in_json() {
    // JSON is the default format of `registry`.
    assert_stops_in_json(&["registry"]);
}

#[test]
fn context_reports_in_json() {
    assert_stops_in_json(&["--context", "--format", "json"]);
}

#[test]
fn lint_reports_in_sarif() {
    for &state in STATES {
        let dir = repository();
        let Some(cause) = break_config(dir.path(), state) else {
            continue;
        };
        let output = git_std(dir.path(), &["lint", "feat: a", "--format", "sarif"]);
        assert_eq!(output.status.code(), Some(2), "{state:?}");
        let json: serde_json::Value = serde_json::from_slice(&output.stdout)
            .unwrap_or_else(|e| panic!("{state:?}: {e}: {output:?}"));
        let invocation = &json["runs"][0]["invocations"][0];
        assert_eq!(invocation["executionSuccessful"], false, "{state:?}");
        let message = json["runs"][0]["results"][0]["message"]["text"]
            .as_str()
            .unwrap();
        assert_cause(message, state, &cause);
        let rule = &json["runs"][0]["results"][0]["ruleId"];
        let notice = &invocation["toolExecutionNotifications"][0]["descriptor"]["id"];
        assert!(
            [rule, notice].contains(&&serde_json::json!("GITSTD-IO-READ")),
            "{state:?}: {json}"
        );
    }
}

#[test]
fn a_bump_changes_nothing() {
    for &state in STATES {
        // Git cannot add a file that it cannot read.
        #[cfg(unix)]
        if matches!(state, Broken::NoPermission) {
            continue;
        }
        let dir = repository();
        break_config(dir.path(), state);
        // Commit the file, so that the tree is clean and only the file stops the bump.
        git(dir.path(), &["add", "-A"]);
        git(
            dir.path(),
            &["commit", "-qm", "chore: config", "--allow-empty"],
        );
        let before = git(dir.path(), &["status", "--porcelain"]);
        assert_eq!(before, "", "{state:?}");
        let head = git(dir.path(), &["rev-parse", "HEAD"]);
        let output = git_std(dir.path(), &["bump", "--yes"]);
        assert_eq!(output.status.code(), Some(2), "{state:?}: {output:?}");
        assert_eq!(
            git(dir.path(), &["status", "--porcelain"]),
            before,
            "{state:?}"
        );
        assert_eq!(git(dir.path(), &["rev-parse", "HEAD"]), head, "{state:?}");
        assert_eq!(git(dir.path(), &["tag"]), "v1.0.0\n", "{state:?}");
    }
}

#[cfg(unix)]
#[test]
fn the_commit_msg_hook_refuses_the_commit() {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    for &state in STATES {
        let dir = repository();
        let hooks = dir.path().join(".githooks");
        fs::create_dir(&hooks).unwrap();
        fs::write(
            hooks.join("commit-msg.hooks"),
            "! git std lint --file {msg}\n",
        )
        .unwrap();
        let shim = hooks.join("commit-msg");
        fs::write(&shim, standard_githooks::generate_shim("commit-msg")).unwrap();
        fs::set_permissions(&shim, fs::Permissions::from_mode(0o755)).unwrap();
        git(dir.path(), &["config", "core.hooksPath", ".githooks"]);
        let Some(cause) = break_config(dir.path(), state) else {
            continue;
        };
        let head = git(dir.path(), &["rev-parse", "HEAD"]);

        let binary = Path::new(env!("CARGO_BIN_EXE_git-std"));
        let mut path = vec![binary.parent().unwrap().to_path_buf()];
        path.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));
        let output = isolated("git", dir.path())
            .env("PATH", std::env::join_paths(path).unwrap())
            .args(["commit", "--allow-empty", "-m", "feat: a"])
            .output()
            .unwrap();

        let stderr = text(&output.stderr);
        assert!(!output.status.success(), "{state:?}: {stderr}");
        assert_cause(&stderr, state, &cause);
        assert_eq!(
            stderr.matches("git commit --no-verify").count(),
            1,
            "{state:?}: {stderr}"
        );
        assert_eq!(git(dir.path(), &["rev-parse", "HEAD"]), head, "{state:?}");
    }
}
