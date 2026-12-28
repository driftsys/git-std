//! The hint of `git std doctor` for a hook file that needs a `.hooks` file that is not
//! there.

mod hook_script_support;
mod init_support;

use hook_script_support::{healthy, hints, shim, write_hook};
use init_support::write;

/// The end of the hint: an empty file is enough.
const REMEDY: &str = " \u{2014} create the file; it can be empty";

/// The hints that contain `name`.
fn hints_about(root: &std::path::Path, name: &str) -> Vec<String> {
    let found = hints(root).into_iter();
    found.filter(|hint| hint.contains(name)).collect()
}

/// The text test accepts a name from a variable, so it cannot see the name of the hook.
#[test]
fn a_script_for_the_commands_of_another_hook_is_told_to_create_the_file() {
    let repo = healthy();
    let root = repo.path();
    write_hook(root, "pre-commit", &shim("pre-commit"));
    write(root, ".githooks/pre-commit.hooks", "! true\n");
    let script =
        "#!/bin/sh\nfor hook in pre-commit; do git std hook run \"$hook\" || exit 1; done\n";
    write_hook(root, "pre-push", script);

    let found = hints_about(root, "pre-push");
    assert_eq!(found.len(), 1, "{found:#?}");
    let start = "cannot read .githooks/pre-push.hooks: ";
    assert!(found[0].contains(start), "{found:#?}");
    assert!(found[0].ends_with(REMEDY), "{found:#?}");

    write(root, ".githooks/pre-push.hooks", "");
    assert_eq!(hints_about(root, "pre-push"), [""; 0]);
}

#[test]
fn a_shim_without_its_hooks_file_is_told_to_create_the_file() {
    let repo = healthy();
    let root = repo.path();
    write_hook(root, "pre-commit", &shim("pre-commit"));

    let found = hints(root);
    assert_eq!(found.len(), 1, "{found:#?}");
    let start = "cannot read .githooks/pre-commit.hooks: ";
    assert!(found[0].contains(start), "{found:#?}");
    assert!(found[0].ends_with(REMEDY), "{found:#?}");
}

/// Git never starts a file with the name of the bootstrap hook or of a bump hook.
#[test]
fn a_file_with_the_name_of_a_hook_that_git_does_not_run_needs_no_hooks_file() {
    for name in ["bootstrap", "pre-bump"] {
        let repo = healthy();
        let root = repo.path();
        write_hook(root, name, "#!/bin/sh\ngit std hook run \"$1\"\n");
        assert_eq!(hints(root), [""; 0], "{name}");
    }
}

/// `doctor` gives no 'create the file' remedy for a link without a target.
#[cfg(unix)]
#[test]
fn a_hooks_file_that_is_a_link_without_a_target_has_no_remedy() {
    let repo = healthy();
    let root = repo.path();
    let link = root.join(".githooks/pre-commit.hooks");
    std::os::unix::fs::symlink("nowhere", link).unwrap();

    let found = hints(root);
    assert_eq!(found.len(), 1, "{found:#?}");
    let start = "cannot read .githooks/pre-commit.hooks: ";
    assert!(found[0].contains(start), "{found:#?}");
    assert!(!found[0].contains("create the file"), "{found:#?}");
}
