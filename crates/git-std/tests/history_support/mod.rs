//! Run git-std in a test repository without the configuration of the user.

use std::path::Path;

use crate::tag_support::git;

pub const MONOREPO: &str = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"a\"\n";

pub fn run(root: &Path, args: &[&str]) -> std::process::Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_git-std"))
        .current_dir(root)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_STD_YES", "1")
        .output()
        .unwrap()
}

pub fn bump(root: &Path, args: &[&str]) {
    let output = run(root, &[&["bump"], args].concat());
    assert!(output.status.success(), "{output:?}");
}

pub fn commit(root: &Path, file: &str, content: &str, message: &str) {
    let path = root.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "-m", message]);
}

pub fn new_tags(root: &Path) -> String {
    git(root, &["tag", "--points-at", "HEAD"])
}
