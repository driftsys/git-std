//! #624 — a fix-mode pre-commit hook saves its stash as a backup when a
//! command changes a file outside the staged set whose original content only
//! the stash holds.

#[path = "../support/mod.rs"]
mod support;

use snapbox::cmd::Command;
use support::TestRepo;

fn stash_list(repo: &TestRepo) -> Vec<String> {
    repo.git(&["stash", "list", "--format=%H"])
        .lines()
        .map(str::to_string)
        .collect()
}

#[test]
fn hook_saves_backup_when_command_changes_untracked_file() {
    let mut repo = TestRepo::new().with_hooks_file("pre-commit", "~ echo changed > notes.txt\n");
    repo.add_commit("chore: init");
    repo.write("staged.txt", "staged\n");
    repo.git(&["add", "staged.txt"]);
    repo.write("notes.txt", "my notes\n");

    let output = Command::new(TestRepo::bin_path())
        .args(["--color", "never", "hook", "run", "pre-commit"])
        .current_dir(repo.path())
        .output()
        .expect("run hook");

    assert!(output.status.success());
    assert!(stash_list(&repo).is_empty());
    let sha = repo.git(&["rev-parse", "refs/git-std/backup"]);
    let stderr = String::from_utf8_lossy(&output.stderr).replace(sha.as_str(), "<backup>");
    snapbox::assert_data_eq!(
        stderr,
        snapbox::str![[r#"
...
warning: notes.txt: changed by a hook command but not staged
  hint: the original content is saved in refs/git-std/backup (<backup>) — restore a file with `git restore --source=<backup> -- <file>`, or `--source=<backup>^3` for an untracked file; `git reflog refs/git-std/backup` lists earlier backups

"#]]
    );
    assert_eq!(
        repo.git(&["show", &format!("{sha}^3:notes.txt")]),
        "my notes"
    );
}

#[test]
fn hook_reports_nothing_when_commands_leave_outside_files_alone() {
    let mut repo = TestRepo::new().with_hooks_file("pre-commit", "~ true\n");
    repo.add_commit("chore: init");
    repo.write("staged.txt", "staged\n");
    repo.git(&["add", "staged.txt"]);
    repo.write("notes.txt", "my notes\n");
    repo.write("file-1.txt", "my edit\n");

    let output = Command::new(TestRepo::bin_path())
        .args(["--color", "never", "hook", "run", "pre-commit"])
        .current_dir(repo.path())
        .output()
        .expect("run hook");

    assert!(output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!stderr.contains("warning"), "{stderr}");
    assert!(stash_list(&repo).is_empty());
    assert_eq!(repo.read("file-1.txt"), "my edit\n");
}
