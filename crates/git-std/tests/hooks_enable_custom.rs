//! `git std hook enable` and `disable` change only the shims of git-std (#819).

mod hook_script_support;
mod init_support;

use hook_script_support::{SCRIPT, healthy, outdated_shim, shim, std_in, write_hook};
use init_support::read;

/// The command fails, and its message names the command, the hook and the file.
fn assert_refused(root: &std::path::Path, command: &str, hook: &str, file: &str) {
    let (code, _, error) = std_in(root, &["hook", command, hook]);
    assert_eq!(code, 1, "{command}: {error}");
    let expected = format!("cannot {command} {hook}: .githooks/{file} is not a git-std shim");
    assert!(error.contains(&expected), "{error}");
}

#[test]
fn an_active_script_stays() {
    for has_off in [false, true] {
        let repo = healthy();
        let root = repo.path();
        write_hook(root, "commit-msg", SCRIPT);
        if has_off {
            write_hook(root, "commit-msg.off", &shim("commit-msg"));
        }

        for command in ["disable", "enable"] {
            assert_refused(root, command, "commit-msg", "commit-msg");
            assert_eq!(read(root, ".githooks/commit-msg"), SCRIPT);
            let off = root.join(".githooks/commit-msg.off");
            assert_eq!(off.exists(), has_off);
            if has_off {
                assert_eq!(read(root, ".githooks/commit-msg.off"), shim("commit-msg"));
            }
        }
    }
}

#[test]
fn a_script_that_runs_the_commands_stays_too() {
    let repo = healthy();
    let root = repo.path();
    let script = format!("#!/bin/sh\nmake lint\n{}", shim("pre-commit"));
    write_hook(root, "pre-commit", &script);
    assert_refused(root, "disable", "pre-commit", "pre-commit");
    assert_eq!(read(root, ".githooks/pre-commit"), script);
}

#[test]
fn a_disabled_script_stays() {
    let repo = healthy();
    let root = repo.path();
    write_hook(root, "pre-push.off", SCRIPT);
    assert_refused(root, "enable", "pre-push", "pre-push.off");
    // The script can be the hook, but only the user can decide that.
    let (_, _, error) = std_in(root, &["hook", "enable", "pre-push"]);
    let remedy = "to use it as the hook, rename it to .githooks/pre-push";
    assert!(error.contains(remedy), "{error}");
    let (code, _, error) = std_in(root, &["hook", "disable", "pre-push"]);
    assert_eq!(code, 0, "{error}");
    assert!(error.contains("pre-push is already disabled"), "{error}");

    write_hook(root, "pre-push", &shim("pre-push"));
    assert_refused(root, "disable", "pre-push", "pre-push.off");
    assert_eq!(read(root, ".githooks/pre-push"), shim("pre-push"));
    assert_eq!(read(root, ".githooks/pre-push.off"), SCRIPT);
}

#[test]
fn disable_leaves_no_active_shim() {
    for text in [shim("pre-commit"), outdated_shim("pre-commit")] {
        for has_off in [false, true] {
            let repo = healthy();
            let root = repo.path();
            write_hook(root, "pre-commit", &text);
            if has_off {
                write_hook(root, "pre-commit.off", &shim("pre-commit"));
            }

            let (code, _, error) = std_in(root, &["hook", "disable", "pre-commit"]);

            assert_eq!(code, 0, "{error}");
            assert!(error.contains("pre-commit disabled"), "{error}");
            assert!(!root.join(".githooks/pre-commit").exists());
            assert_eq!(read(root, ".githooks/pre-commit.off"), text);
        }
    }
}

#[cfg(unix)]
mod unix {
    use super::*;
    use hook_script_support::set_mode;
    use std::fmt::Write;
    use std::os::unix::fs::{MetadataExt, symlink};
    use std::path::Path;

    #[test]
    fn enable_adds_the_execute_permission() {
        // The new mode is 755, whatever the other bits were.
        for (name, mode) in [
            ("pre-commit", 0o644),
            ("pre-commit.off", 0o644),
            ("pre-commit", 0o600),
        ] {
            let repo = healthy();
            let root = repo.path();
            write_hook(root, name, &shim("pre-commit"));
            set_mode(&root.join(".githooks").join(name), mode);

            let (code, _, error) = std_in(root, &["hook", "enable", "pre-commit"]);

            assert_eq!(code, 0, "{error}");
            assert!(error.contains("pre-commit enabled"), "{error}");
            let mode = root.join(".githooks/pre-commit").metadata().unwrap().mode();
            assert_eq!(mode & 0o777, 0o755);
        }
    }

    /// Without the permission to write the current text, the hook stays disabled.
    #[test]
    fn enable_changes_the_name_last() {
        let repo = healthy();
        let root = repo.path();
        write_hook(root, "pre-commit.off", &outdated_shim("pre-commit"));
        let off = root.join(".githooks/pre-commit.off");
        set_mode(&off, 0o444);
        if std::fs::OpenOptions::new().write(true).open(&off).is_ok() {
            return; // This user, for example root, can write each file.
        }

        let (code, _, error) = std_in(root, &["hook", "enable", "pre-commit"]);

        assert_eq!(code, 1, "{error}");
        assert!(error.contains("cannot enable pre-commit: "), "{error}");
        assert!(!root.join(".githooks/pre-commit").exists());
        let text = read(root, ".githooks/pre-commit.off");
        assert_eq!(text, outdated_shim("pre-commit"));
    }

    /// Without the permission to change the name, the hook stays enabled.
    #[test]
    fn disable_reports_a_name_that_it_cannot_change() {
        let repo = healthy();
        let root = repo.path();
        write_hook(root, "pre-commit", &shim("pre-commit"));
        let hooks = root.join(".githooks");
        set_mode(&hooks, 0o555);
        if std::fs::write(hooks.join("probe"), "").is_ok() {
            return; // This user, for example root, can write in each directory.
        }

        let (code, _, error) = std_in(root, &["hook", "disable", "pre-commit"]);

        set_mode(&hooks, 0o755);
        assert_eq!(code, 1, "{error}");
        assert!(error.contains("cannot disable pre-commit: "), "{error}");
        assert!(!error.contains("pre-commit disabled"), "{error}");
        assert_eq!(read(root, ".githooks/pre-commit"), shim("pre-commit"));
    }

    const STATES: [&str; 8] = [
        "missing",
        "shim",
        "outdated shim",
        "script",
        "link to a shim",
        "link without a target",
        "directory",
        "unreadable file",
    ];

    /// Create `name` in `state`. The targets of the links are outside of `.githooks`.
    fn create(root: &Path, name: &str, state: &str) {
        let path = root.join(".githooks").join(name);
        let target = format!("target-{name}");
        match state {
            "missing" => {}
            "shim" => write_hook(root, name, &shim("pre-push")),
            "outdated shim" => write_hook(root, name, &outdated_shim("pre-push")),
            "script" => {
                write_hook(root, name, SCRIPT);
                set_mode(&path, 0o600);
            }
            "link to a shim" => {
                std::fs::write(root.join(&target), shim("pre-push")).unwrap();
                set_mode(&root.join(&target), 0o600);
                symlink(format!("../{target}"), path).unwrap();
            }
            "link without a target" => symlink(format!("../{target}"), path).unwrap(),
            "directory" => std::fs::create_dir(path).unwrap(),
            "unreadable file" => {
                write_hook(root, name, SCRIPT);
                set_mode(&path, 0o000);
            }
            _ => unreachable!(),
        }
    }

    /// The type, mode, identity and content of `name` and of the target of its link.
    fn record(root: &Path, name: &str) -> String {
        let path = root.join(".githooks").join(name);
        let mut record = String::new();
        for path in [path, root.join(format!("target-{name}"))] {
            let link = std::fs::read_link(&path).ok();
            let content = std::fs::read(&path).ok();
            let file = path.symlink_metadata().ok();
            let file = file.map(|file| (file.mode(), file.ino(), file.len(), file.mtime_nsec()));
            writeln!(record, "{link:?} {file:?} {content:?}").unwrap();
        }
        record
    }

    /// Each pair of an active and a disabled entry.
    #[test]
    fn no_entry_of_the_user_changes() {
        let is_shim = |state: &str| ["shim", "outdated shim"].contains(&state);
        let is_custom = |state: &str| state != "missing" && !is_shim(state);
        for active in STATES {
            for off in STATES {
                for command in ["enable", "disable"] {
                    let case = format!("{command}: active {active}, disabled {off}");
                    let repo = healthy();
                    let root = repo.path();
                    create(root, "pre-push", active);
                    create(root, "pre-push.off", off);
                    let both = || record(root, "pre-push") + &record(root, "pre-push.off");
                    let before = both();

                    let (code, _, error) = std_in(root, &["hook", command, "pre-push"]);

                    let has_refusal = is_custom(active)
                        || is_custom(off) && (active == "missing") == (command == "enable");
                    let is_absent = active == "missing" && off == "missing";
                    let expected = i32::from(has_refusal || is_absent);
                    assert_eq!(code, expected, "{case}: {error}");
                    let refusal = error.contains("is not a git-std shim");
                    assert_eq!(refusal, has_refusal, "{case}: {error}");
                    if has_refusal {
                        assert_eq!(both(), before, "{case}");
                    } else if is_custom(off) {
                        assert!(before.ends_with(&record(root, "pre-push.off")), "{case}");
                    }
                }
            }
        }
    }
}

#[test]
fn enabling_warns_about_a_missing_commands_file() {
    let repo = healthy();
    write_hook(repo.path(), "pre-commit.off", &shim("pre-commit"));
    for _ in 0..2 {
        let (code, _, output) = std_in(repo.path(), &["hook", "enable", "pre-commit"]);
        assert_eq!(code, 0, "{output}");
        assert!(
            output.contains("warning: cannot read .githooks/pre-commit.hooks:")
                && output.contains("the pre-commit hook fails until this file can be read"),
            "{output}"
        );
    }
}

#[test]
fn enabling_prints_no_warning_when_the_commands_file_can_be_read() {
    let repo = healthy();
    write_hook(repo.path(), "pre-commit.off", &shim("pre-commit"));
    write_hook(repo.path(), "pre-commit.hooks", "true\n");
    let (code, _, output) = std_in(repo.path(), &["hook", "enable", "pre-commit"]);
    assert_eq!(code, 0, "{output}");
    assert!(!output.contains("warning"), "{output}");
}

#[test]
fn enabling_warns_when_the_commands_file_is_a_directory() {
    let repo = healthy();
    write_hook(repo.path(), "pre-commit.off", &shim("pre-commit"));
    std::fs::create_dir(repo.path().join(".githooks/pre-commit.hooks")).unwrap();

    let (code, _, output) = std_in(repo.path(), &["hook", "enable", "pre-commit"]);
    assert_eq!(code, 0, "{output}");
    assert!(
        output.contains("warning: cannot read .githooks/pre-commit.hooks:"),
        "{output}"
    );
}
