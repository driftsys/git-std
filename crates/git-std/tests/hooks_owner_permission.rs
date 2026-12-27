//! The execute permission of a hook file is the one of its owner: Git starts the hook
//! as the user, who normally owns the file.
#![cfg(unix)]

mod hook_script_support;
mod init_support;

use std::os::unix::fs::MetadataExt;
use std::path::Path;

use hook_script_support::{healthy, hints, runs, set_mode, shim, state, std_in, write_hook};
use init_support::write;

fn mode(root: &Path, name: &str) -> u32 {
    let file = root.join(".githooks").join(name);
    file.metadata().unwrap().mode() & 0o777
}

/// Only the group or the other users can execute the file.
const NOT_FOR_THE_OWNER: [u32; 2] = [0o655, 0o645];

#[test]
fn a_shim_that_the_owner_cannot_execute_is_reported_and_repaired() {
    for start in NOT_FOR_THE_OWNER {
        let repo = healthy();
        let root = repo.path();
        write_hook(root, "pre-commit", &shim("pre-commit"));
        write(root, ".githooks/pre-commit.hooks", "! touch \"$PWD/ran\"\n");
        set_mode(&root.join(".githooks/pre-commit"), start);

        let expected = ("not executable".to_owned(), false);
        assert_eq!(state(root, "pre-commit"), expected, "{start:o}");
        let hint = ".githooks/pre-commit is not executable, so Git does not run it";
        let found = hints(root);
        assert_eq!(found.len(), 1, "{start:o}: {found:#?}");
        assert!(found[0].contains(hint), "{start:o}: {found:#?}");

        let (code, _, output) = std_in(root, &["hook", "enable", "pre-commit"]);

        assert_eq!(code, 0, "{start:o}: {output}");
        assert!(output.contains("pre-commit enabled"), "{start:o}: {output}");
        assert_eq!(mode(root, "pre-commit"), 0o755, "{start:o}");
        assert!(runs(root), "{start:o}");
    }
}

#[test]
fn enable_repairs_the_permission_of_a_disabled_shim() {
    for start in NOT_FOR_THE_OWNER {
        let repo = healthy();
        let root = repo.path();
        write_hook(root, "pre-commit.off", &shim("pre-commit"));
        set_mode(&root.join(".githooks/pre-commit.off"), start);

        let (code, _, output) = std_in(root, &["hook", "enable", "pre-commit"]);

        assert_eq!(code, 0, "{start:o}: {output}");
        assert_eq!(mode(root, "pre-commit"), 0o755, "{start:o}");
    }
}

#[test]
fn a_shim_that_only_the_owner_can_execute_is_enabled() {
    let repo = healthy();
    let root = repo.path();
    write_hook(root, "pre-commit", &shim("pre-commit"));
    write(root, ".githooks/pre-commit.hooks", "! true\n");
    set_mode(&root.join(".githooks/pre-commit"), 0o700);

    assert_eq!(state(root, "pre-commit"), ("enabled".to_owned(), true));
    let (code, _, output) = std_in(root, &["hook", "enable", "pre-commit"]);

    assert_eq!(code, 0, "{output}");
    assert!(output.contains("pre-commit is already enabled"), "{output}");
    assert_eq!(mode(root, "pre-commit"), 0o700);
}
