//! What `git std hook enable` changes in a shim, and when `git std doctor` advises it (#819).

mod hook_script_support;
mod init_support;

use std::path::Path;

use hook_script_support::{healthy, outdated_shim, shim, state, std_in, write_hook};
use init_support::read;

/// A shim that the user changed.
const EDITED: &str = "#!/usr/bin/env -S bash -l\n\
                      # See the wiki.\n\
                      exec git std hook run pre-commit -- \"$@\"\n";

/// Run `git std hook enable <hook>`. Returns the message.
fn enable(root: &Path, hook: &str) -> String {
    let (code, _, error) = std_in(root, &["hook", "enable", hook]);
    assert_eq!(code, 0, "{error}");
    assert_eq!(state(root, hook), ("enabled".to_owned(), true));
    error
}

#[test]
fn enable_changes_only_what_is_wrong() {
    let hook = "pre-commit";
    let outdated = |text: &str| text.replace("git std hook run", "git std hooks run");
    let windows = |text: &str| text.replace('\n', "\r\n");
    // The first versions wrote no comment.
    let first = format!("#!/bin/bash\nexec git std hook run {hook} -- \"$@\"\n");
    let comment = EDITED.replace(
        "See the wiki.",
        "exec git std hooks run pre-commit -- \"$@\"",
    );
    let command_only = EDITED.replace("\"$@\"\n", "\"$@\"\r\n");
    let last_line = windows(EDITED).trim_end_matches('\n').to_owned();
    let mut wrong = Vec::new();
    for (case, before, after) in [
        ("generated", shim(hook), shim(hook)),
        ("edited", EDITED.to_owned(), EDITED.to_owned()),
        ("outdated command in a comment", comment.clone(), comment),
        ("v0.4.0", outdated_shim(hook), shim(hook)),
        ("v0.2.0", outdated(&first), first),
        ("generated, Windows", windows(&shim(hook)), shim(hook)),
        ("edited, Windows", windows(EDITED), EDITED.to_owned()),
        (
            "edited, Windows, outdated",
            outdated(&windows(EDITED)),
            EDITED.to_owned(),
        ),
        (
            "carriage return after the command",
            command_only,
            EDITED.to_owned(),
        ),
        (
            "no line feed at the end",
            last_line,
            EDITED.trim_end().to_owned(),
        ),
    ] {
        for name in ["pre-commit", "pre-commit.off"] {
            let repo = healthy();
            let root = repo.path();
            write_hook(root, name, &before);
            let is_same = before == after && name == hook;
            let expected = if is_same {
                "is already enabled"
            } else {
                "pre-commit enabled"
            };

            let (code, _, message) = std_in(root, &["hook", "enable", hook]);

            let path = root.join(".githooks/pre-commit");
            let text = std::fs::read_to_string(path).unwrap_or_default();
            if code != 0 || text != after || !message.contains(expected) {
                wrong.push(format!("{case}, {name}: exit {code}, {message}{text:?}"));
                continue;
            }
            assert!(!root.join(".githooks/pre-commit.off").exists());
            assert!(enable(root, hook).contains("already enabled"), "{case}");
            assert_eq!(read(root, ".githooks/pre-commit"), after, "{case}");
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn disable_and_enable_keep_an_edited_shim() {
    let repo = healthy();
    let root = repo.path();
    write_hook(root, "pre-commit", EDITED);
    let (code, _, error) = std_in(root, &["hook", "disable", "pre-commit"]);
    assert_eq!(code, 0, "{error}");
    enable(root, "pre-commit");
    assert_eq!(read(root, ".githooks/pre-commit"), EDITED);
}

#[cfg(unix)]
mod unix {
    use super::*;
    use hook_script_support::{SCRIPT, commits, hints, runs, set_mode};
    use init_support::write;
    use std::os::unix::fs::MetadataExt;

    #[test]
    fn enable_adds_only_the_permission() {
        let repo = healthy();
        let root = repo.path();
        write_hook(root, "pre-commit", EDITED);
        set_mode(&root.join(".githooks/pre-commit"), 0o644);
        assert!(enable(root, "pre-commit").contains("pre-commit enabled"));
        assert_eq!(read(root, ".githooks/pre-commit"), EDITED);
    }

    #[test]
    fn a_working_shim_is_not_written() {
        let repo = healthy();
        let root = repo.path();
        write_hook(root, "pre-commit", EDITED);
        let path = root.join(".githooks/pre-commit");
        set_mode(&path, 0o555);
        let changed = || {
            let file = path.metadata().unwrap();
            (file.mode(), file.ctime(), file.ctime_nsec())
        };
        let before = changed();
        assert!(enable(root, "pre-commit").contains("already enabled"));
        assert_eq!(changed(), before);
    }

    /// In a shell that cannot make a file larger than 0 bytes, each write to a file fails.
    const NO_FILE_CAN_GROW: &str = "trap '' XFSZ; ulimit -f 0; ";

    /// An empty hook with an execute permission would pass every commit without a check.
    #[test]
    fn a_write_that_fails_leaves_the_old_text() {
        let repo = healthy();
        let root = repo.path();
        let before = "#!/bin/sh\nexec git std hooks run pre-commit -- \"$@\"\n";
        write_hook(root, "pre-commit", before);
        let shell = |script: &str| {
            let mut command = init_support::isolated("sh", root);
            command.args(["-c", &format!("{NO_FILE_CAN_GROW}{script}")]);
            command.arg(env!("CARGO_BIN_EXE_git-std")).output().unwrap()
        };
        // The test needs this property of the shell and of the system.
        let probe = shell("echo text > probe");
        assert!(!probe.status.success(), "{probe:?}");
        assert_eq!(read(root, "probe"), "");

        let output = shell("exec \"$0\" --color never hook enable pre-commit");

        let error = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{error}");
        assert!(error.contains("cannot enable pre-commit"), "{error}");
        let after = std::fs::read(root.join(".githooks/pre-commit")).unwrap();
        assert_eq!(String::from_utf8_lossy(&after), before);
    }

    /// The repaired text is shorter. No byte of the old text stays behind it.
    #[test]
    fn a_shorter_text_replaces_the_whole_file() {
        let repo = healthy();
        let root = repo.path();
        write_hook(root, "pre-commit", &EDITED.replace('\n', "\r\n"));
        enable(root, "pre-commit");
        let after = std::fs::read(root.join(".githooks/pre-commit")).unwrap();
        assert_eq!(after, EDITED.as_bytes());
    }

    #[test]
    fn the_repaired_shim_runs_the_commands() {
        let repo = healthy();
        let root = repo.path();
        let text = "#!/bin/sh\r\n# Note\r\nexec git std hooks run pre-commit -- \"$@\"\r\n";
        write_hook(root, "pre-commit", text);
        assert!(!runs(root));
        enable(root, "pre-commit");
        let after = "#!/bin/sh\n# Note\nexec git std hook run pre-commit -- \"$@\"\n";
        assert_eq!(read(root, ".githooks/pre-commit"), after);
        assert!(runs(root));
    }

    #[test]
    fn the_repaired_shim_gives_the_right_argument() {
        let repo = healthy();
        let root = repo.path();
        let lint = "! git std lint --file {msg}\n";
        write(root, ".githooks/commit-msg.hooks", lint);
        let text = shim("commit-msg").replace("\"$@\"\n", "\"$@\"\r\n");
        write_hook(root, "commit-msg", &text);
        assert!(!commits(root));
        enable(root, "commit-msg");
        assert_eq!(read(root, ".githooks/commit-msg"), shim("commit-msg"));
        assert!(commits(root));
    }

    /// One hint for each outdated shim, and its advice removes exactly this hint.
    #[test]
    fn doctor_advises_enable_for_each_outdated_shim() {
        let repo = healthy();
        let root = repo.path();
        let hooks = ["pre-commit", "commit-msg", "pre-push"];
        // Without commands too: the hook fails.
        let commands = ["", "! true\n", "! true\n"];
        for ((hook, mode), commands) in hooks.into_iter().zip([0o755, 0o644, 0o755]).zip(commands) {
            write(root, &format!(".githooks/{hook}.hooks"), commands);
            write_hook(root, hook, &outdated_shim(hook));
            set_mode(&root.join(".githooks").join(hook), mode);
        }
        for done in 0..hooks.len() {
            let found = hints(root);
            assert_eq!(found.len(), hooks.len() - done, "{found:#?}");
            for (hook, hint) in hooks[done..].iter().zip(&found) {
                let file = format!(".githooks/{hook} is an outdated");
                assert!(hint.contains(&file), "{hint}");
                let advice = format!("run 'git std hook enable {hook}'");
                assert!(hint.contains(&advice), "{hint}");
                assert!(!hint.contains("git std init"), "{hint}");
            }
            enable(root, hooks[done]);
        }
        assert_eq!(hints(root), [""; 0]);
    }

    /// `git std init` changes neither file of such a hook.
    #[test]
    fn the_advice_works_beside_a_disabled_script() {
        let repo = healthy();
        let root = repo.path();
        write(root, ".githooks/pre-commit.hooks", "! true\n");
        write_hook(root, "pre-commit", &outdated_shim("pre-commit"));
        write_hook(root, "pre-commit.off", SCRIPT);
        let off = root.join(".githooks/pre-commit.off");
        set_mode(&off, 0o600);
        let found = hints(root);
        assert_eq!(found.len(), 1, "{found:#?}");
        let advice = "run 'git std hook enable pre-commit'";
        assert!(found[0].contains(advice), "{found:#?}");

        enable(root, "pre-commit");

        assert_eq!(hints(root), [""; 0]);
        assert_eq!(read(root, ".githooks/pre-commit.off"), SCRIPT);
        assert_eq!(off.metadata().unwrap().mode() & 0o777, 0o600);
        assert!(runs(root));
    }

    #[test]
    fn a_disabled_outdated_shim_gives_no_hint() {
        let repo = healthy();
        let root = repo.path();
        write(root, ".githooks/pre-commit.hooks", "! true\n");
        write_hook(root, "pre-commit.off", &outdated_shim("pre-commit"));
        assert_eq!(hints(root), [""; 0]);
    }
}
