//! What `git std lfs install` does to the `pre-push` shim, and when.
#![cfg(unix)]

mod init_support;

use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use init_support::{init, isolated, repository};

/// A repository after `git std init` with the hook `pre-push` enabled.
fn with_pre_push() -> tempfile::TempDir {
    let repo = repository(&[]);
    let (code, messages) = init(repo.path(), "pre-push", &[]);
    assert_eq!(code, 0, "{messages}");
    repo
}

/// Run `git std lfs install` with a script in the place of Git LFS. Returns the exit code
/// and the messages.
fn install(root: &Path) -> (i32, String) {
    let bin = root.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let lfs = bin.join("git-lfs");
    std::fs::write(&lfs, "#!/bin/sh\nexit 0\n").unwrap();
    set_mode(&lfs, 0o755);
    let path = std::env::var_os("PATH").unwrap();
    let paths = std::iter::once(bin).chain(std::env::split_paths(&path));
    let output = isolated(env!("CARGO_BIN_EXE_git-std"), root)
        .env("PATH", std::env::join_paths(paths).unwrap())
        .args(["--color", "never", "lfs", "install"])
        .output()
        .unwrap();
    let messages = String::from_utf8_lossy(&output.stderr).into_owned();
    (output.status.code().unwrap(), messages)
}

fn set_mode(path: &Path, mode: u32) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

fn mode(path: &Path) -> u32 {
    path.metadata().unwrap().permissions().mode() & 0o777
}

#[test]
fn install_repairs_a_shim_that_the_owner_cannot_execute() {
    let repo = with_pre_push();
    let shim = repo.path().join(".githooks/pre-push");
    set_mode(&shim, 0o655);

    let (code, messages) = install(repo.path());

    assert_eq!(code, 0, "{messages}");
    assert_eq!(mode(&shim), 0o755);
}
