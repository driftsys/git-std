//! What `git std hook list` and `git std doctor` say about a hook file that does not run
//! the commands of its `.hooks` file (#819).

mod hook_script_support;
mod init_support;

use hook_script_support::{SCRIPT, healthy, shim, state, std_in, write_hook};
use init_support::{git, write};

const NO_CALL: &str = "custom script, no git-std call";

/// `git std doctor` ends with exit code 1, and the only hint contains each of `texts`.
fn assert_hint(root: &std::path::Path, texts: &[&str]) {
    let (code, _, output) = std_in(root, &["doctor"]);
    assert_eq!(code, 1, "{output}");
    let hints: Vec<&str> = output.lines().filter(|l| l.contains("hint:")).collect();
    assert_eq!(hints.len(), 1, "{output}");
    for text in texts {
        assert!(hints[0].contains(text), "{text}: {output}");
    }
    let (code, json, _) = std_in(root, &["doctor", "--format", "json"]);
    assert_eq!(code, 1);
    assert!(json.contains("\"fail\""), "{json}");
}

fn assert_no_hint(root: &std::path::Path) {
    let (code, _, output) = std_in(root, &["doctor"]);
    assert_eq!(code, 0, "{output}");
}

#[test]
fn a_script_that_does_not_run_the_commands_is_reported() {
    for script in [
        SCRIPT,
        "",
        "#!/bin/sh\n# git std hook run commit-msg\nmake lint\n",
        "#!/bin/sh\ngit std hook run commit-msg-x -- \"$@\"\n",
        "#!/bin/sh\ngit std hook run commit-msg2\n",
        "#!/bin/sh\ngit std hook run pre-commit\n",
    ] {
        let repo = healthy();
        let root = repo.path();
        write(
            root,
            ".githooks/commit-msg.hooks",
            "! git std lint --file {msg}\n",
        );
        write_hook(root, "commit-msg", script);

        assert_eq!(
            state(root, "commit-msg"),
            (NO_CALL.to_owned(), false),
            "{script}"
        );
        assert_hint(
            root,
            &[
                ".githooks/commit-msg is a custom script, and its text has no call of",
                "if the commands of .githooks/commit-msg.hooks do not run, add",
                "add 'git std hook run commit-msg -- \"$@\"' to the script or remove the commands;",
            ],
        );
        let (_, _, output) = std_in(root, &["doctor"]);
        let line = format!("commit-msg ({NO_CALL})");
        assert!(output.lines().any(|l| l.trim() == line), "{output}");
    }
}

#[test]
fn a_script_without_commands_gives_no_hint() {
    let repo = healthy();
    let root = repo.path();
    write_hook(root, "pre-commit", SCRIPT);
    assert_no_hint(root);
    write(root, ".githooks/pre-commit.hooks", "# no command\n");
    assert_no_hint(root);
    assert_eq!(state(root, "pre-commit"), (NO_CALL.to_owned(), false));
}

#[test]
fn a_script_that_runs_the_commands_is_enabled() {
    for call in [
        "git std hook run pre-commit",
        "  git std hook run pre-commit -- \"$@\" || exit 1",
        "make lint && git-std hook run pre-commit; echo done",
        "git std hook run pre-commit-x; git std hook run pre-commit",
        "git std hook run \"$(basename \"$0\")\" -- \"$@\"",
    ] {
        let repo = healthy();
        let root = repo.path();
        write(root, ".githooks/pre-commit.hooks", "! true\n");
        write_hook(
            root,
            "pre-commit",
            &format!("#!/bin/sh\nmake lint\n{call}\n"),
        );

        let expected = ("custom script".to_owned(), true);
        assert_eq!(state(root, "pre-commit"), expected, "{call}");
        assert_no_hint(root);
    }
}

/// A script for several hooks gets the name of the hook from its own name.
#[test]
fn a_script_with_the_name_in_a_variable_needs_the_hooks_file() {
    let repo = healthy();
    let root = repo.path();
    let script = "#!/bin/sh\nexec git std hook run \"$(basename \"$0\")\" -- \"$@\"\n";
    write_hook(root, "pre-push", script);
    assert_hint(root, &["cannot read .githooks/pre-push.hooks: "]);
}

#[test]
fn a_shim_is_enabled_and_a_missing_one_is_disabled() {
    let repo = healthy();
    let root = repo.path();
    write(root, ".githooks/pre-push.hooks", "! true\n");
    write_hook(root, "pre-push.off", SCRIPT);
    assert_eq!(state(root, "pre-push"), ("disabled".to_owned(), false));
    assert_no_hint(root);
    write_hook(root, "pre-push", &shim("pre-push"));
    assert_eq!(state(root, "pre-push"), ("enabled".to_owned(), true));
    assert_no_hint(root);
}

#[test]
fn a_linked_worktree_has_its_own_hook_files() {
    let repo = healthy();
    let root = repo.path();
    write_hook(root, "pre-commit", &shim("pre-commit"));
    write(root, ".githooks/pre-commit.hooks", "! true\n");
    git(root, &["add", "."]);
    let commit = ["commit", "--quiet", "--no-verify", "-m", "chore: hooks"];
    git(root, &commit);
    let parent = tempfile::tempdir().unwrap();
    let tree = parent.path().join("tree");
    let path = tree.to_str().unwrap();
    git(root, &["worktree", "add", "--quiet", "-b", "other", path]);

    write_hook(&tree, "pre-commit", SCRIPT);

    assert_eq!(state(&tree, "pre-commit"), (NO_CALL.to_owned(), false));
    assert_eq!(state(root, "pre-commit"), ("enabled".to_owned(), true));
    let (code, _, error) = std_in(&tree.join(".githooks"), &["hook", "disable", "pre-commit"]);
    assert_eq!(code, 1, "{error}");
    let (code, _, error) = std_in(root, &["hook", "disable", "pre-commit"]);
    assert_eq!(code, 0, "{error}");
}

#[cfg(unix)]
mod unix {
    const WINDOWS: &str = "Windows line ends";

    use super::*;
    use hook_script_support::{commits, hints, outdated_shim, runs, set_mode};
    use std::os::unix::fs::symlink;

    #[test]
    fn a_shim_without_permission_is_reported() {
        let repo = healthy();
        let root = repo.path();
        write_hook(root, "pre-commit", &shim("pre-commit"));
        write(root, ".githooks/pre-commit.hooks", "! true\n");
        set_mode(&root.join(".githooks/pre-commit"), 0o644);
        assert_eq!(
            state(root, "pre-commit"),
            ("not executable".to_owned(), false)
        );
        assert_hint(root, &[".githooks/pre-commit is not executable"]);
    }

    #[test]
    fn other_entries_are_custom_scripts() {
        for (case, description) in [
            ("directory", "is a directory, so"),
            ("link to a directory", "is a directory, so"),
            ("missing target", "is a link without a target, so"),
            (
                "outdated target",
                "is a custom script, and its text has no call",
            ),
        ] {
            let repo = healthy();
            let root = repo.path();
            let path = root.join(".githooks/pre-commit");
            write(root, ".githooks/pre-commit.hooks", "! true\n");
            write_hook(root, "../shared", &outdated_shim("pre-commit"));
            match case {
                "directory" => std::fs::create_dir(path).unwrap(),
                "link to a directory" => symlink("..", path).unwrap(),
                "missing target" => symlink("../missing", path).unwrap(),
                _ => symlink("../shared", path).unwrap(),
            }
            assert_eq!(
                state(root, "pre-commit"),
                (NO_CALL.to_owned(), false),
                "{case}"
            );
            let file = format!(".githooks/pre-commit {description}");
            assert_hint(root, &[&file, ".githooks/pre-commit.hooks"]);
        }
    }

    #[test]
    fn a_hook_is_enabled_if_git_runs_its_commands() {
        let shim = shim("pre-commit");
        let call = "#!/bin/sh\ngit std hook run pre-commit -- \"$@\"\n";
        let name = "#!/bin/sh\ngit std hook run \"$(basename \"$0\")\" -- \"$@\"\n";
        // The label of the file, and of a link to it: a link is a custom script.
        const NOT_EXECUTABLE: (&str, &str) = ("not executable", "not executable");
        const CUSTOM: (&str, &str) = ("custom script", "custom script");
        let outdated = outdated_shim("pre-commit");
        for (text, mode, expected, labels) in [
            (shim.as_str(), 0o755, true, ("enabled", "custom script")),
            (&shim, 0o644, false, NOT_EXECUTABLE),
            (&outdated, 0o755, false, ("outdated shim", NO_CALL)),
            (SCRIPT, 0o755, false, (NO_CALL, NO_CALL)),
            (call, 0o755, true, CUSTOM),
            (name, 0o755, true, CUSTOM),
            (call, 0o644, false, NOT_EXECUTABLE),
        ] {
            for is_link in [false, true] {
                let repo = healthy();
                let root = repo.path();
                let name = if is_link { "../shared" } else { "pre-commit" };
                write_hook(root, name, text);
                set_mode(&root.join(".githooks").join(name), mode);
                if is_link {
                    symlink("../shared", root.join(".githooks/pre-commit")).unwrap();
                }
                let case = format!("{text:?}, mode {mode:o}, link {is_link}");
                let label = if is_link { labels.1 } else { labels.0 };
                let expected_state = (label.to_owned(), expected);
                assert_eq!(state(root, "pre-commit"), expected_state, "{case}");
                assert_eq!(runs(root), expected, "{case}");
                if expected {
                    assert_no_hint(root);
                }
            }
        }
    }

    /// The label names the line ends, and `doctor` reports both causes.
    #[test]
    fn windows_line_ends_and_no_permission_are_both_reported() {
        let repo = healthy();
        let root = repo.path();
        let text = shim("pre-commit").replace('\n', "\r\n");
        write_hook(root, "pre-commit", &text);
        write(root, ".githooks/pre-commit.hooks", "! true\n");
        set_mode(&root.join(".githooks/pre-commit"), 0o644);

        assert_eq!(state(root, "pre-commit"), (WINDOWS.to_owned(), false));
        let found = hints(root);
        assert_eq!(found.len(), 2, "{found:#?}");
        let permission = ".githooks/pre-commit is not executable";
        assert!(found[0].contains(permission), "{found:#?}");
        let line_ends = ".githooks/pre-commit has Windows line ends";
        assert!(found[1].contains(line_ends), "{found:#?}");
    }

    /// Git cannot start a file with a carriage return at the end of its `#!` line.
    #[test]
    fn a_shim_with_windows_line_ends_is_reported_and_repaired() {
        for text in [shim("pre-commit"), outdated_shim("pre-commit")] {
            let repo = healthy();
            let root = repo.path();
            write_hook(root, "pre-commit", &text.replace('\n', "\r\n"));
            // Without commands too: the hook fails.
            for commands in ["", "! true\n"] {
                write(root, ".githooks/pre-commit.hooks", commands);
                let expected = (WINDOWS.to_owned(), false);
                assert_eq!(state(root, "pre-commit"), expected);
                let repair = "run 'git std hook enable pre-commit'";
                assert_hint(
                    root,
                    &[".githooks/pre-commit has Windows line ends", repair],
                );
            }
            assert!(!runs(root));

            let (code, _, error) = std_in(root, &["hook", "enable", "pre-commit"]);

            assert_eq!(code, 0, "{error}");
            assert_eq!(state(root, "pre-commit"), ("enabled".to_owned(), true));
            assert_no_hint(root);
            assert!(runs(root));
        }
    }

    #[test]
    fn a_script_with_windows_line_ends_is_reported() {
        let call = "#!/bin/sh\ngit std hook run pre-commit -- \"$@\"\n";
        for text in [SCRIPT, call] {
            for is_link in [false, true] {
                let repo = healthy();
                let root = repo.path();
                let name = if is_link { "../shared" } else { "pre-commit" };
                write_hook(root, name, &text.replace('\n', "\r\n"));
                if is_link {
                    symlink("../shared", root.join(".githooks/pre-commit")).unwrap();
                }
                write(root, ".githooks/pre-commit.hooks", "! true\n");
                assert_eq!(state(root, "pre-commit"), (WINDOWS.to_owned(), false));
                assert_hint(root, &[".githooks/pre-commit has Windows line ends"]);
                let (_, _, output) = std_in(root, &["doctor"]);
                assert!(!output.contains("hook enable"), "{output}");
                assert!(!runs(root));
            }
        }
    }

    /// The carriage return is a part of the last argument of the command.
    #[test]
    fn a_carriage_return_after_the_command_is_reported() {
        let hook = "commit-msg";
        let script = shim(hook).replace("exec ", "");
        for (text, is_shim) in [
            (shim(hook), true),
            (outdated_shim(hook), true),
            (script, false),
        ] {
            let repo = healthy();
            let root = repo.path();
            let lint = "! git std lint --file {msg}\n";
            write(root, ".githooks/commit-msg.hooks", lint);
            write_hook(root, hook, &text.replace("\"$@\"\n", "\"$@\"\r\n"));
            assert!(!commits(root), "{text}");
            assert_eq!(state(root, hook), (WINDOWS.to_owned(), false), "{text}");
            let cause = ".githooks/commit-msg has Windows line ends";
            assert_hint(root, &[cause]);
            let (_, _, output) = std_in(root, &["doctor"]);
            let repair = output.contains("run 'git std hook enable commit-msg'");
            assert_eq!(repair, is_shim, "{output}");
        }
    }

    /// Both causes are reported, because the permission alone does not repair the hook.
    #[test]
    fn a_script_without_the_call_and_without_permission_has_no_call() {
        let repo = healthy();
        let root = repo.path();
        write(root, ".githooks/pre-commit.hooks", "! true\n");
        write_hook(root, "pre-commit", SCRIPT);
        set_mode(&root.join(".githooks/pre-commit"), 0o644);
        assert_eq!(state(root, "pre-commit"), (NO_CALL.to_owned(), false));
        let found = hints(root);
        assert_eq!(found.len(), 2, "{found:#?}");
        assert!(found[0].contains("is not executable"), "{found:#?}");
        assert!(found[1].contains("its text has no call"), "{found:#?}");
    }

    #[test]
    fn a_script_that_cannot_be_read_is_reported() {
        let repo = healthy();
        let root = repo.path();
        write(root, ".githooks/pre-commit.hooks", "! true\n");
        write_hook(root, "pre-commit", SCRIPT);
        let path = root.join(".githooks/pre-commit");
        set_mode(&path, 0o111);
        if std::fs::read(&path).is_ok() {
            return; // This user, for example root, can read each file.
        }
        assert_hint(root, &["cannot read .githooks/pre-commit: "]);
    }

    /// The text has the call, so the permission is the only cause.
    #[test]
    fn a_script_with_the_call_but_without_permission_is_not_executable() {
        let repo = healthy();
        let root = repo.path();
        write(root, ".githooks/pre-commit.hooks", "! true\n");
        let script = "#!/bin/sh\ngit std hook run pre-commit\n";
        write_hook(root, "pre-commit", script);
        set_mode(&root.join(".githooks/pre-commit"), 0o644);
        let expected = ("not executable".to_owned(), false);
        assert_eq!(state(root, "pre-commit"), expected);
        assert_hint(root, &[".githooks/pre-commit is not executable"]);
    }

    /// Only the `#!` line and the line with the command count.
    #[test]
    fn a_carriage_return_in_another_line_is_no_windows_line_end() {
        for start in ["#!/bin/sh\n", ""] {
            let repo = healthy();
            let root = repo.path();
            let text = "# comment\r\ngit std hook run pre-commit -- \"$@\"\n";
            write_hook(root, "pre-commit", &format!("{start}{text}"));
            let expected = ("custom script".to_owned(), true);
            assert_eq!(state(root, "pre-commit"), expected, "{start}");
            assert!(runs(root), "{start}");
        }
    }

    #[test]
    fn a_script_can_have_another_encoding() {
        let repo = healthy();
        let root = repo.path();
        let script: &[u8] = b"#!/bin/sh\n# caf\xe9\ngit std hook run pre-commit -- \"$@\"\n";
        // The lines of a shim: git-std does not change a file that is not UTF-8.
        let shim = b"#!/bin/bash\n# caf\xe9\nexec git std hook run pre-commit -- \"$@\"\n";
        for text in [script, shim] {
            write_hook(root, "pre-commit", "");
            std::fs::write(root.join(".githooks/pre-commit"), text).unwrap();
            let expected = ("custom script".to_owned(), true);
            assert_eq!(state(root, "pre-commit"), expected);
            assert!(runs(root));
            std::fs::remove_file(root.join("ran")).unwrap();
        }
    }

    /// The hook would fail as soon as it has the permission.
    #[test]
    fn a_missing_hooks_file_is_reported_without_permission_too() {
        let repo = healthy();
        let root = repo.path();
        write_hook(root, "pre-commit", &shim("pre-commit"));
        set_mode(&root.join(".githooks/pre-commit"), 0o644);
        let (code, _, output) = std_in(root, &["doctor"]);
        assert_eq!(code, 1, "{output}");
        let missing = "cannot read .githooks/pre-commit.hooks: ";
        assert!(output.contains(missing), "{output}");
    }
}
