//! The files of `git std init` when the user accepts the Git LFS setup (#793, #795).
#![cfg(unix)]

mod init_support;

use std::os::fd::FromRawFd;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;
use std::process::Stdio;

use init_support::{git, init, isolated, read, repository, staged, write};

const SCRIPT: &str = "#!/bin/sh\nexit 0\n";
const ENTRY: &str = "! [delete] git lfs pre-push \"$@\"";

/// Run `git std init` with `args` in a terminal, with a Git LFS that does nothing, and answer
/// the question about Git LFS with yes. Returns the exit code and the messages.
fn init_with_lfs(root: &Path, args: &[&str]) -> (i32, String) {
    let tools = tempfile::tempdir().unwrap();
    let lfs = tools.path().join("git-lfs");
    std::fs::write(&lfs, SCRIPT).unwrap();
    std::fs::set_permissions(&lfs, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!(
        "{}:{}",
        tools.path().display(),
        std::env::var("PATH").unwrap()
    );

    let (mut master, mut slave) = (-1, -1);
    let null = std::ptr::null_mut();
    // SAFETY: openpty sets two owned descriptors if it succeeds.
    let result = unsafe { libc::openpty(&mut master, &mut slave, null, null.cast(), null.cast()) };
    assert_eq!(result, 0);
    // SAFETY: openpty returned these valid descriptors.
    let (mut master, slave) = unsafe {
        (
            std::fs::File::from_raw_fd(master),
            std::fs::File::from_raw_fd(slave),
        )
    };
    std::io::Write::write_all(&mut master, b"y\n").unwrap();
    let output = isolated(env!("CARGO_BIN_EXE_git-std"), root)
        .env("GIT_STD_HOOKS_ENABLE", "none")
        .env("PATH", path)
        .args(["--color", "never", "init"])
        .args(args)
        .stdin(Stdio::from(slave))
        .output()
        .unwrap();
    let messages = String::from_utf8_lossy(&output.stderr).into_owned();
    (output.status.code().unwrap(), messages)
}

fn lfs_repository() -> tempfile::TempDir {
    repository(&[(".gitattributes", "*.bin filter=lfs\n")])
}

#[test]
fn the_files_that_the_lfs_setup_changed_are_staged() {
    for is_second_run in [false, true] {
        let repo = lfs_repository();
        let root = repo.path();
        if is_second_run {
            init(root, "none", &[]);
            git(root, &["commit", "-qnm", "chore: set up"]);
        }

        let (code, messages) = init_with_lfs(root, &[]);

        assert_eq!(code, 0, "{messages}");
        assert!(read(root, ".githooks/pre-push.hooks").contains(ENTRY));
        assert!(root.join(".githooks/pre-push").is_file());
        assert!(!root.join(".githooks/pre-push.off").exists());
        git(root, &["commit", "-qnm", "chore: set up LFS"]);
        assert_eq!(git(root, &["status", "--porcelain"]), "");
    }
}

#[test]
fn a_custom_pre_push_script_stays_and_the_other_files_are_staged() {
    let repo = lfs_repository();
    let root = repo.path();
    write(root, ".githooks/pre-push", SCRIPT);

    let (code, messages) = init_with_lfs(root, &[]);

    assert_eq!(code, 1, "{messages}");
    assert!(messages.contains("pre-push hook is custom"), "{messages}");
    assert_eq!(read(root, ".githooks/pre-push"), SCRIPT);
    let status = git(root, &["status", "--porcelain"]);
    let unstaged = status.lines().filter(|line| !line.starts_with("A  "));
    assert_eq!(unstaged.collect::<Vec<_>>(), ["?? .githooks/pre-push"]);
}

#[test]
fn the_lfs_setup_does_not_write_through_a_link() {
    let repo = lfs_repository();
    let root = repo.path();
    write(root, "shared.hooks", "? make test\n");
    std::fs::create_dir(root.join(".githooks")).unwrap();
    symlink("../shared.hooks", root.join(".githooks/pre-push.hooks")).unwrap();
    let status_before = git(root, &["status", "--porcelain"]);

    let (code, messages) = init_with_lfs(root, &[]);

    assert_eq!(code, 1, "{messages}");
    let error = "error: cannot configure Git LFS: .githooks/pre-push.hooks is a link";
    assert!(messages.contains(error), "{messages}");
    let hint = "replace the link with a regular file, or do not configure Git LFS";
    assert!(messages.contains(hint), "{messages}");
    assert!(!messages.contains("--force"), "{messages}");
    assert_eq!(read(root, "shared.hooks"), "? make test\n");
    assert_eq!(git(root, &["status", "--porcelain"]), status_before);
    let hook_files = std::fs::read_dir(root.join(".githooks")).unwrap();
    assert_eq!(hook_files.count(), 1);
    let config = git(root, &["config", "--local", "--list"]);
    assert!(
        !config.to_lowercase().contains("core.hookspath"),
        "{config}"
    );
}

#[test]
fn force_replaces_the_link_before_the_lfs_setup() {
    let repo = lfs_repository();
    let root = repo.path();
    write(root, "shared.hooks", "? make test\n");
    std::fs::create_dir(root.join(".githooks")).unwrap();
    symlink("../shared.hooks", root.join(".githooks/pre-push.hooks")).unwrap();

    let (code, messages) = init_with_lfs(root, &["--force"]);

    assert_eq!(code, 0, "{messages}");
    assert_eq!(read(root, "shared.hooks"), "? make test\n");
    assert!(!root.join(".githooks/pre-push.hooks").is_symlink());
    assert!(read(root, ".githooks/pre-push.hooks").contains(ENTRY));
}

const SHIM: &str = "#!/bin/bash\n# Managed by git-std — do not edit.\n\
                    # Configure commands in .githooks/pre-push.hooks\n\
                    exec git std hook run pre-push -- \"$@\"\n";

#[test]
fn a_linked_pre_push_hook_stays_and_the_mode_of_its_target_too() {
    let repo = lfs_repository();
    let root = repo.path();
    write(root, "shared/pre-push", SHIM);
    let target = root.join("shared/pre-push");
    std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o644)).unwrap();
    std::fs::create_dir(root.join(".githooks")).unwrap();
    symlink("../shared/pre-push", root.join(".githooks/pre-push")).unwrap();

    let (code, messages) = init_with_lfs(root, &[]);

    assert_eq!(code, 1, "{messages}");
    assert!(messages.contains("pre-push hook is custom"), "{messages}");
    assert!(root.join(".githooks/pre-push").is_symlink());
    assert_eq!(
        target.metadata().unwrap().permissions().mode() & 0o777,
        0o644
    );
    assert!(!staged(root).contains(".githooks/pre-push\n"));
}

/// The active hook is a shim, so the LFS setup works. It does not change the shim.
#[test]
fn a_disabled_script_does_not_prevent_the_lfs_setup() {
    let repo = lfs_repository();
    let root = repo.path();
    write(root, ".githooks/pre-push", SHIM);
    let shim = root.join(".githooks/pre-push");
    std::fs::set_permissions(&shim, std::fs::Permissions::from_mode(0o755)).unwrap();
    write(root, ".githooks/pre-push.off", SCRIPT);

    let (code, messages) = init_with_lfs(root, &[]);

    assert_eq!(code, 0, "{messages}");
    assert!(read(root, ".githooks/pre-push.hooks").contains(ENTRY));
    assert_eq!(read(root, ".githooks/pre-push.off"), SCRIPT);
    assert_eq!(
        git(root, &["ls-files", "--others", "--exclude-standard"]),
        ".githooks/pre-push\n.githooks/pre-push.off\n"
    );
}

#[test]
fn an_edit_in_a_hook_file_that_has_the_lfs_command_is_not_staged() {
    let repo = lfs_repository();
    let root = repo.path();
    init_with_lfs(root, &[]);
    git(root, &["commit", "-qnm", "chore: set up LFS"]);
    let edited = read(root, ".githooks/pre-push.hooks") + "? make test\n";
    write(root, ".githooks/pre-push.hooks", &edited);

    let (code, messages) = init_with_lfs(root, &[]);

    assert_eq!(code, 0, "{messages}");
    assert_eq!(read(root, ".githooks/pre-push.hooks"), edited);
    assert_eq!(staged(root), "");
}
