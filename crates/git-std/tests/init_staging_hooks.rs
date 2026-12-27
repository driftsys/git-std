//! `git std init` stages each hook that it changes completely (#795).

mod init_support;

use init_support::{git, init, read, repository, staged, write};

#[cfg(unix)]
#[test]
fn the_removal_of_the_other_name_of_a_shim_is_staged() {
    use std::os::unix::fs::PermissionsExt;

    let repo = init_support::initialized(&[]);
    let root = repo.path();
    let off = root.join(".githooks/pre-commit.off");
    std::fs::rename(root.join(".githooks/pre-commit"), &off).unwrap();
    std::fs::set_permissions(&off, std::fs::Permissions::from_mode(0o644)).unwrap();

    let (code, messages) = init(root, "none", &[]);

    assert_eq!(code, 0, "{messages}");
    let status = git(root, &["status", "--porcelain", "--no-renames"]);
    assert_eq!(
        status,
        "D  .githooks/pre-commit\nA  .githooks/pre-commit.off\n"
    );
}

#[test]
fn a_shim_in_the_place_of_a_tracked_directory_is_staged() {
    let repo = repository(&[(".githooks/pre-commit/run.sh", "#!/bin/sh\n")]);
    let root = repo.path();
    std::fs::remove_dir_all(root.join(".githooks/pre-commit")).unwrap();

    let (code, messages) = init(root, "pre-commit", &[]);

    assert_eq!(code, 0, "{messages}");
    let files = git(root, &["ls-files", ".githooks/pre-commit"]);
    assert_eq!(files, ".githooks/pre-commit\n");
    assert_eq!(git(root, &["diff", "--name-only"]), "");
}

/// In a clone, an active shim without its `.hooks` file makes the hook fail.
#[test]
fn the_untracked_commands_of_an_active_shim_are_staged() {
    let repo = repository(&[]);
    let root = repo.path();
    for hook in ["pre-commit", "pre-push"] {
        write(root, &format!(".githooks/{hook}.hooks"), "! true\n");
    }

    let (code, messages) = init(root, "pre-commit", &[]);

    assert_eq!(code, 0, "{messages}");
    assert_eq!(read(root, ".githooks/pre-commit.hooks"), "! true\n");
    let staged = staged(root);
    assert!(staged.contains(".githooks/pre-commit\n"), "{staged}");
    assert!(staged.contains(".githooks/pre-commit.hooks\n"), "{staged}");
    // This hook is not active.
    assert!(!staged.contains(".githooks/pre-push.hooks\n"), "{staged}");
}

#[test]
fn an_edit_of_the_tracked_commands_of_an_active_shim_is_not_staged() {
    let repo = repository(&[(".githooks/pre-commit.hooks", "! true\n")]);
    let root = repo.path();
    write(root, ".githooks/pre-commit.hooks", "! false\n");

    let (code, messages) = init(root, "pre-commit", &[]);

    assert_eq!(code, 0, "{messages}");
    assert!(staged(root).contains(".githooks/pre-commit\n"));
    let unstaged = git(root, &["diff", "--name-only"]);
    assert_eq!(unstaged, ".githooks/pre-commit.hooks\n");
}

/// A clone does not get the shim, so the hook does not run there.
#[test]
fn the_commands_of_an_ignored_shim_are_not_staged() {
    let repo = repository(&[(".gitignore", ".githooks/pre-commit\n")]);
    let root = repo.path();
    write(root, ".githooks/pre-commit.hooks", "! true\n");

    let (code, messages) = init(root, "pre-commit", &[]);

    assert_eq!(code, 0, "{messages}");
    assert!(root.join(".githooks/pre-commit").is_file());
    let untracked = git(root, &["ls-files", "--others", "--exclude-standard"]);
    assert_eq!(untracked, ".githooks/pre-commit.hooks\n", "{messages}");
}
