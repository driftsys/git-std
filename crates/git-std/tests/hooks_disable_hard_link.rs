//! `git std hook disable` for a hook file and an `.off` file that are hard links to one
//! file (#862). A rename of one name to the other does nothing and reports no error.
#![cfg(unix)]

mod hook_script_support;
mod init_support;

use hook_script_support::{healthy, set_mode, shim, state, std_in, write_hook};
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

/// Without the permission to write in the directory, both names stay. On macOS the rename
/// fails; on Linux it does nothing without an error, and the removal fails.
#[test]
fn disable_reports_an_active_name_that_it_cannot_remove() {
    let repo = healthy();
    let root = repo.path();
    let hook = "pre-commit";
    write_hook(root, hook, &shim(hook));
    let hooks = root.join(".githooks");
    std::fs::hard_link(hooks.join(hook), hooks.join("pre-commit.off")).unwrap();
    set_mode(&hooks, 0o555);
    if std::fs::write(hooks.join("probe"), "").is_ok() {
        return; // This user, for example root, can write in each directory.
    }

    let (code, _, output) = std_in(root, &["hook", "disable", hook]);

    set_mode(&hooks, 0o755);
    assert_eq!(code, 1, "{output}");
    assert!(output.contains("cannot disable pre-commit: "), "{output}");
    assert!(!output.contains("disabled"), "{output}");
    #[cfg(target_os = "linux")]
    assert!(
        output.contains("cannot remove .githooks/pre-commit: "),
        "{output}"
    );
    assert_eq!(read(root, ".githooks/pre-commit"), shim(hook));
    assert_eq!(read(root, ".githooks/pre-commit.off"), shim(hook));
}
