//! `git std lfs install` in a repository that has no `pre-push` hook file.

mod hook_script_support;
mod init_support;

use hook_script_support::{healthy, std_in};

#[test]
fn install_without_a_hook_file_names_init() {
    let repo = healthy();
    let root = repo.path();

    let (code, _, error) = std_in(root, &["lfs", "install"]);

    assert_eq!(code, 1, "{error}");
    assert!(error.contains("run 'git std init' first"), "{error}");
    assert!(!root.join(".githooks/pre-push").exists());
    assert!(!root.join(".githooks/pre-push.off").exists());
}
