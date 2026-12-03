//! #632 — a fix-mode pre-commit hook keeps a staged deletion whose file is
//! still in the work tree, and leaves that file untracked with its content.

#[path = "../support/mod.rs"]
mod support;

use snapbox::cmd::Command;
use support::TestRepo;

#[test]
fn hook_keeps_file_removed_from_index_with_git_rm_cached() {
    let mut repo = TestRepo::new().with_hooks_file("pre-commit", "~ true\n");
    repo.write("notes.txt", "my notes\n");
    repo.git(&["add", "notes.txt"]);
    repo.add_commit("chore: init");
    repo.git(&["rm", "--cached", "--quiet", "notes.txt"]);
    repo.write("notes.txt", "my local notes\n");

    let output = Command::new(TestRepo::bin_path())
        .args(["--color", "never", "hook", "run", "pre-commit"])
        .current_dir(repo.path())
        .output()
        .expect("run hook");

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    assert!(!stderr.contains("warning"), "{stderr}");
    assert_eq!(
        repo.git(&["diff", "--cached", "--name-status"]),
        "D\tnotes.txt"
    );
    assert_eq!(repo.read("notes.txt"), "my local notes\n");
    assert_eq!(repo.git(&["stash", "list"]), "");
}
