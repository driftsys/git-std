use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use assert_cmd::Command;

pub(super) fn init(root: &Path) {
    let status = std::process::Command::new("git")
        .arg("init")
        .current_dir(root)
        .status()
        .expect("git init");
    assert!(status.success());
    Command::cargo_bin("git-std")
        .expect("binary")
        .arg("init")
        .env("GIT_STD_HOOKS_ENABLE", "none")
        .current_dir(root)
        .assert()
        .success();
}

pub(super) fn fake_lfs(root: &Path, body: &str) -> String {
    let bin = root.join("bin");
    std::fs::create_dir_all(&bin).expect("bin");
    let executable = bin.join("git-lfs");
    std::fs::write(&executable, body).expect("fake LFS");
    std::fs::set_permissions(executable, std::fs::Permissions::from_mode(0o755))
        .expect("executable LFS");
    format!("{}:{}", bin.display(), std::env::var("PATH").expect("PATH"))
}
