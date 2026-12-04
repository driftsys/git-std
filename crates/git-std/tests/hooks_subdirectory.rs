//! #638 — a fix-mode pre-commit hook run by hand from a subdirectory keeps
//! the staged state, as a run from the top of the work tree does.
//!
//! Git lists staged paths relative to the top of the work tree. The hook
//! must give them back to Git and to the file system relative to the same
//! top, not to the current directory.

use std::path::Path;
use std::process::Command as StdCommand;

use assert_cmd::Command;

fn git(dir: &Path, args: &[&str]) -> String {
    let output = StdCommand::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout)
        .trim_end_matches('\n')
        .to_string()
}

/// Commit `notes.txt`, `staged.txt` and `sub/keep.txt`, and write the hook.
fn init_repo(dir: &Path, hook_lines: &str) {
    git(dir, &["init"]);
    git(dir, &["config", "user.name", "Test"]);
    git(dir, &["config", "user.email", "test@test.com"]);
    std::fs::create_dir(dir.join("sub")).unwrap();
    for file in ["notes.txt", "staged.txt", "sub/keep.txt"] {
        std::fs::write(dir.join(file), format!("{file} committed\n")).unwrap();
    }
    git(dir, &["add", "."]);
    git(dir, &["commit", "-m", "initial"]);
    std::fs::create_dir_all(dir.join(".githooks")).unwrap();
    std::fs::write(dir.join(".githooks/pre-commit.hooks"), hook_lines).unwrap();
}

/// Run the hook in `dir/sub`, expect success, and return the standard error.
fn run_hook_in_subdirectory(dir: &Path) -> String {
    let output = Command::cargo_bin("git-std")
        .unwrap()
        .args(["--color", "never", "hook", "run", "pre-commit"])
        .current_dir(dir.join("sub"))
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(output.status.success(), "hook failed: {stderr}");
    stderr
}

fn staged_status(dir: &Path) -> String {
    git(dir, &["diff", "--cached", "--name-status", "--no-renames"])
}

fn read(dir: &Path, file: &str) -> String {
    std::fs::read_to_string(dir.join(file)).unwrap()
}

/// A staged edit stays staged, and the hook does not report the staged file
/// as deleted by the formatter.
#[test]
fn staged_edit_stays_staged_from_a_subdirectory() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ true\n");
    std::fs::write(dir.path().join("staged.txt"), "staged\n").unwrap();
    git(dir.path(), &["add", "staged.txt"]);

    let stderr = run_hook_in_subdirectory(dir.path());

    assert!(!stderr.contains("deleted by formatter"), "{stderr}");
    assert_eq!(staged_status(dir.path()), "M\tstaged.txt", "{stderr}");
    assert_eq!(git(dir.path(), &["diff", "--name-only"]), "", "{stderr}");
    assert_eq!(read(dir.path(), "staged.txt"), "staged\n");
    assert_eq!(git(dir.path(), &["stash", "list"]), "", "{stderr}");
}

/// A formatter change of a staged file is staged, also when the formatter
/// runs from a subdirectory.
#[test]
fn formatter_change_is_staged_from_a_subdirectory() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ echo formatted >> ../staged.txt\n");
    std::fs::write(dir.path().join("staged.txt"), "staged\n").unwrap();
    git(dir.path(), &["add", "staged.txt"]);

    let stderr = run_hook_in_subdirectory(dir.path());

    assert!(!stderr.contains("deleted by formatter"), "{stderr}");
    assert_eq!(staged_status(dir.path()), "M\tstaged.txt", "{stderr}");
    assert_eq!(
        git(dir.path(), &["show", ":staged.txt"]),
        "staged\nformatted"
    );
    assert_eq!(git(dir.path(), &["diff", "--name-only"]), "", "{stderr}");
}

/// A deletion staged with `git rm` stays staged.
#[test]
fn staged_deletion_stays_staged_from_a_subdirectory() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ true\n");
    git(dir.path(), &["rm", "--quiet", "notes.txt"]);

    let stderr = run_hook_in_subdirectory(dir.path());

    assert_eq!(staged_status(dir.path()), "D\tnotes.txt", "{stderr}");
    assert!(!dir.path().join("notes.txt").exists());
    assert_eq!(git(dir.path(), &["stash", "list"]), "", "{stderr}");
}

/// A file removed from the index with `git rm --cached` stays staged as
/// deleted, and the file on disk keeps its content.
#[test]
fn removed_from_index_file_stays_staged_as_deleted_from_a_subdirectory() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ true\n");
    git(dir.path(), &["rm", "--cached", "--quiet", "notes.txt"]);
    std::fs::write(dir.path().join("notes.txt"), "my notes\n").unwrap();

    let stderr = run_hook_in_subdirectory(dir.path());

    assert_eq!(staged_status(dir.path()), "D\tnotes.txt", "{stderr}");
    assert_eq!(read(dir.path(), "notes.txt"), "my notes\n");
    assert_eq!(git(dir.path(), &["stash", "list"]), "", "{stderr}");
}

/// The unstaged edit of a staged file stays unstaged, and the staged content
/// stays staged (#607).
#[test]
fn unstaged_edit_of_staged_file_is_kept_from_a_subdirectory() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ true\n");
    std::fs::write(dir.path().join("staged.txt"), "staged\n").unwrap();
    git(dir.path(), &["add", "staged.txt"]);
    std::fs::write(dir.path().join("staged.txt"), "staged\nnot staged\n").unwrap();

    let stderr = run_hook_in_subdirectory(dir.path());

    assert_eq!(git(dir.path(), &["show", ":staged.txt"]), "staged");
    assert_eq!(read(dir.path(), "staged.txt"), "staged\nnot staged\n");
    assert_eq!(git(dir.path(), &["stash", "list"]), "", "{stderr}");
}

/// A staged rename stays staged.
#[test]
fn staged_rename_stays_staged_from_a_subdirectory() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ true\n");
    git(dir.path(), &["mv", "notes.txt", "renamed.txt"]);

    let stderr = run_hook_in_subdirectory(dir.path());

    assert_eq!(
        git(dir.path(), &["diff", "--cached", "--name-status"]),
        "R100\tnotes.txt\trenamed.txt",
        "{stderr}"
    );
    assert_eq!(
        git(dir.path(), &["status", "--porcelain", "--", "*.txt"]),
        "R  notes.txt -> renamed.txt"
    );
    assert_eq!(git(dir.path(), &["stash", "list"]), "", "{stderr}");
}

/// A case-only rename with an unstaged edit of the target keeps the exact
/// name of the target on disk (#604).
#[test]
fn case_only_rename_with_unstaged_edit_from_a_subdirectory() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ true\n");
    git(dir.path(), &["mv", "notes.txt", "NOTES.txt"]);
    std::fs::write(dir.path().join("NOTES.txt"), "edited\n").unwrap();

    let stderr = run_hook_in_subdirectory(dir.path());

    assert_eq!(
        git(dir.path(), &["diff", "--cached", "--name-status"]),
        "R100\tnotes.txt\tNOTES.txt",
        "{stderr}"
    );
    assert_eq!(
        top_level_text_files(dir.path()),
        ["NOTES.txt", "staged.txt"],
        "{stderr}"
    );
    assert_eq!(read(dir.path(), "NOTES.txt"), "edited\n");
    assert_eq!(git(dir.path(), &["stash", "list"]), "", "{stderr}");
}

/// A swap of two names that differ in case (`notes.txt` to `STAGED.txt`
/// together with `staged.txt` to `NOTES.txt`) keeps the exact name of each
/// target on disk. Each target collides with a rename source, so after the
/// stash apply `case_collision::restore_target_names` renames it to its exact
/// name. On a case-insensitive file system, which the macOS CI job has, the
/// test fails if that step looks for the targets in the current directory
/// instead of the top of the work tree (#647).
#[test]
fn case_swapping_renames_from_a_subdirectory() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ true\n");
    git(dir.path(), &["mv", "notes.txt", "tmp.txt"]);
    git(dir.path(), &["mv", "staged.txt", "NOTES.txt"]);
    git(dir.path(), &["mv", "tmp.txt", "STAGED.txt"]);
    let before = git(dir.path(), &["diff", "--cached", "--name-status"]);

    let stderr = run_hook_in_subdirectory(dir.path());

    assert_eq!(
        git(dir.path(), &["diff", "--cached", "--name-status"]),
        before,
        "{stderr}"
    );
    assert_eq!(
        top_level_text_files(dir.path()),
        ["NOTES.txt", "STAGED.txt"],
        "{stderr}"
    );
    assert_eq!(read(dir.path(), "NOTES.txt"), "staged.txt committed\n");
    assert_eq!(read(dir.path(), "STAGED.txt"), "notes.txt committed\n");
    assert_eq!(git(dir.path(), &["stash", "list"]), "", "{stderr}");
}

/// Names of the `.txt` files at the top of the work tree, read from the
/// directory listing, which shows the exact case of each name.
fn top_level_text_files(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".txt"))
        .collect();
    names.sort();
    names
}

/// Stage the case-only rename `notes.txt` to `NOTES.txt` in two steps, because
/// `git mv` refuses a target that the file system matches to the source when
/// `core.ignorecase` is not true.
fn stage_case_only_rename(dir: &Path) {
    git(dir, &["mv", "notes.txt", "tmp.txt"]);
    git(dir, &["mv", "tmp.txt", "NOTES.txt"]);
}

/// A case-only rename keeps the exact name of the target on disk when
/// `core.ignorecase` is not true. The hook removes the copy of the source
/// under the top of the work tree, so that the target keeps its name (#638).
fn case_only_rename_from_a_subdirectory(ignore_case: Option<&str>) {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ true\n");
    match ignore_case {
        Some(value) => {
            git(dir.path(), &["config", "core.ignorecase", value]);
        }
        None => {
            // Exits non-zero when the key is absent; that is fine here.
            let _ = StdCommand::new("git")
                .current_dir(dir.path())
                .args(["config", "--unset", "core.ignorecase"])
                .status();
            // A global or system setting would replace the unset case.
            let effective = StdCommand::new("git")
                .current_dir(dir.path())
                .args(["config", "core.ignorecase"])
                .output()
                .unwrap();
            assert!(
                !effective.status.success(),
                "core.ignorecase is set outside the repository"
            );
        }
    }
    stage_case_only_rename(dir.path());

    let stderr = run_hook_in_subdirectory(dir.path());

    assert_eq!(
        git(dir.path(), &["diff", "--cached", "--name-status"]),
        "R100\tnotes.txt\tNOTES.txt",
        "{stderr}"
    );
    assert_eq!(
        top_level_text_files(dir.path()),
        ["NOTES.txt", "staged.txt"],
        "{stderr}"
    );
    assert_eq!(read(dir.path(), "NOTES.txt"), "notes.txt committed\n");
    assert_eq!(git(dir.path(), &["stash", "list"]), "", "{stderr}");
}

#[test]
fn case_only_rename_with_ignorecase_false_from_a_subdirectory() {
    case_only_rename_from_a_subdirectory(Some("false"));
}

#[test]
fn case_only_rename_with_ignorecase_unset_from_a_subdirectory() {
    case_only_rename_from_a_subdirectory(None);
}
