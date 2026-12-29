//! What `git std hook list` and `git std doctor` say about a hook file that does not run
//! the commands of its `.hooks` file (#819).

mod hook_hints;
mod hook_script_support;
mod init_support;

use hook_hints::{NO_CALL, assert_hint, assert_no_hint};
use hook_script_support::{SCRIPT, healthy, shim, state, std_in, write_hook};
use init_support::{git, write};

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
