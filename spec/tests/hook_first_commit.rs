//! #634 — before the first commit, a fix-mode pre-commit hook cannot save
//! untracked files in a stash, so it warns when the work tree has one.

#[path = "../support/mod.rs"]
mod support;

use snapbox::cmd::Command;
use support::TestRepo;

#[test]
fn hook_warns_about_untracked_file_before_first_commit() {
    let repo = TestRepo::new().with_hooks_file("pre-commit", "~ true\n");
    repo.write("staged.txt", "staged\n");
    repo.git(&["add", "."]);
    repo.write("notes.txt", "my notes\n");

    let output = Command::new(TestRepo::bin_path())
        .args(["--color", "never", "hook", "run", "pre-commit"])
        .current_dir(repo.path())
        .output()
        .expect("run hook");

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(0), "{stderr}");
    assert!(
        stderr.contains(
            "warning: fix mode cannot back up untracked or intent-to-add files before the \
             first commit; a command that changes one changes it permanently"
        ),
        "{stderr}"
    );
    assert_eq!(repo.read("notes.txt"), "my notes\n");
}
