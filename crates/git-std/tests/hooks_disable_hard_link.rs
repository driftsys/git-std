//! `git std hook disable` for a hook file and an `.off` file that are hard links to one
//! file (#862). A rename of one name to the other does nothing and reports no error.
#![cfg(unix)]

mod hook_script_support;
mod init_support;

use hook_script_support::{healthy, shim, state, std_in, write_hook};
use init_support::{read, write};

#[test]
fn disable_removes_the_active_name_of_two_hard_links_and_enable_restores_it() {
    let repo = healthy();
    let root = repo.path();
    let hook = "pre-commit";
    write_hook(root, hook, &shim(hook));
    write(root, ".githooks/pre-commit.hooks", "");
    let active = root.join(".githooks/pre-commit");
    let off = root.join(".githooks/pre-commit.off");
    std::fs::hard_link(&active, &off).unwrap();

    let (code, _, output) = std_in(root, &["hook", "disable", hook]);
    assert_eq!(code, 0, "{output}");
    assert_eq!(output.trim(), "\u{2713}  pre-commit disabled");
    assert!(active.symlink_metadata().is_err(), "the active name stays");
    assert_eq!(read(root, ".githooks/pre-commit.off"), shim(hook));
    assert_eq!(state(root, hook), ("disabled".to_owned(), false));

    let (code, _, output) = std_in(root, &["hook", "enable", hook]);
    assert_eq!(code, 0, "{output}");
    assert_eq!(read(root, ".githooks/pre-commit"), shim(hook));
    assert!(off.symlink_metadata().is_err(), "the .off name stays");
    assert_eq!(state(root, hook), ("enabled".to_owned(), true));
}
