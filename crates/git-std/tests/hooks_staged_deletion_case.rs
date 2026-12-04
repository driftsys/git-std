//! #640 — a fix-mode pre-commit hook handles a path that is staged as deleted
//! while a file whose name differs only in case is in the work tree.
//!
//! On a case-insensitive filesystem the file on disk and the deleted path are
//! one name for the stash, and `git stash apply` refuses to restore the
//! untracked file over the committed copy that the stash wrote back. On a
//! case-sensitive filesystem the two names are different files and the hook
//! succeeds, so the tests run there too.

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

/// Commit `notes.txt`, `old.txt` and `staged.txt`, write the hook, and stage a
/// change of `staged.txt`.
fn init_repo(dir: &Path) {
    git(dir, &["init"]);
    git(dir, &["config", "user.name", "Test"]);
    git(dir, &["config", "user.email", "test@test.com"]);
    for file in ["notes.txt", "old.txt", "staged.txt"] {
        std::fs::write(dir.join(file), format!("{file} committed\n")).unwrap();
    }
    git(dir, &["add", "."]);
    git(dir, &["commit", "-m", "initial"]);
    std::fs::create_dir_all(dir.join(".githooks")).unwrap();
    std::fs::write(dir.join(".githooks/pre-commit.hooks"), "~ true\n").unwrap();
    std::fs::write(dir.join("staged.txt"), "staged.txt staged\n").unwrap();
    git(dir, &["add", "--", "staged.txt"]);
}

/// Run the hook, expect success, and return the standard error.
fn run_hook_ok(dir: &Path) -> String {
    let output = Command::cargo_bin("git-std")
        .unwrap()
        .args(["--color", "never", "hook", "run", "pre-commit"])
        .current_dir(dir)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(output.status.success(), "hook failed: {stderr}");
    stderr
}

fn staged_status(dir: &Path) -> String {
    git(dir, &["diff", "--cached", "--name-status", "--no-renames"])
}

/// The names in the directory, so that the test sees the case on disk.
fn names_on_disk(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.ends_with(".txt"))
        .collect();
    names.sort();
    names
}

/// `git rm --cached notes.txt`, then the file is renamed to `Notes.txt`.
#[test]
fn removed_from_index_file_renamed_by_case_keeps_its_name_and_content() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    git(dir.path(), &["rm", "--cached", "--quiet", "notes.txt"]);
    std::fs::rename(dir.path().join("notes.txt"), dir.path().join("Notes.txt")).unwrap();

    let stderr = run_hook_ok(dir.path());

    assert!(
        staged_status(dir.path()).contains("D\tnotes.txt"),
        "deletion must stay staged: {stderr}"
    );
    assert!(names_on_disk(dir.path()).contains(&"Notes.txt".to_string()));
    assert_eq!(
        std::fs::read_to_string(dir.path().join("Notes.txt")).unwrap(),
        "notes.txt committed\n"
    );
    assert_eq!(git(dir.path(), &["stash", "list"]), "", "stash left");
}

/// `git mv old.txt new.txt`, then a new file `Old.txt` is created.
#[test]
fn rename_source_recreated_with_other_case_keeps_its_name_and_content() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    git(dir.path(), &["mv", "old.txt", "new.txt"]);
    std::fs::write(dir.path().join("Old.txt"), "my new file\n").unwrap();

    let stderr = run_hook_ok(dir.path());

    let status = staged_status(dir.path());
    assert!(status.contains("D\told.txt"), "{status}\n{stderr}");
    assert!(status.contains("A\tnew.txt"), "{status}\n{stderr}");
    assert!(names_on_disk(dir.path()).contains(&"Old.txt".to_string()));
    assert_eq!(
        std::fs::read_to_string(dir.path().join("Old.txt")).unwrap(),
        "my new file\n"
    );
    assert_eq!(git(dir.path(), &["stash", "list"]), "", "stash left");
}

/// A file in a directory: `dir/inner.txt` is renamed to `dir/Inner.txt`.
#[test]
fn nested_file_renamed_by_case_keeps_its_name_and_content() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    init_repo(path);
    std::fs::create_dir(path.join("dir")).unwrap();
    std::fs::write(path.join("dir/inner.txt"), "nested\n").unwrap();
    git(path, &["add", "--", "dir"]);
    git(path, &["commit", "-q", "-m", "second", "--", "dir"]);
    git(path, &["rm", "--cached", "--quiet", "dir/inner.txt"]);
    std::fs::rename(path.join("dir/inner.txt"), path.join("dir/Inner.txt")).unwrap();

    let stderr = run_hook_ok(path);

    assert!(staged_status(path).contains("D\tdir/inner.txt"), "{stderr}");
    assert_eq!(names_on_disk(&path.join("dir")), ["Inner.txt"]);
    assert_eq!(
        std::fs::read_to_string(path.join("dir/Inner.txt")).unwrap(),
        "nested\n"
    );
    assert_eq!(git(path, &["stash", "list"]), "", "stash left");
}

/// A name outside ASCII: `é.txt` is renamed to `É.txt`.
#[test]
fn non_ascii_name_renamed_by_case_keeps_its_name_and_content() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    init_repo(path);
    std::fs::write(path.join("é.txt"), "accented\n").unwrap();
    git(path, &["add", "--", "é.txt"]);
    git(path, &["commit", "-q", "-m", "second", "--", "é.txt"]);
    git(path, &["rm", "--cached", "--quiet", "é.txt"]);
    std::fs::rename(path.join("é.txt"), path.join("É.txt")).unwrap();
    std::fs::write(path.join("É.txt"), "edited\n").unwrap();
    git(path, &["config", "core.quotePath", "false"]);

    let stderr = run_hook_ok(path);

    assert!(staged_status(path).contains("D\té.txt"), "{stderr}");
    assert_eq!(
        std::fs::read_to_string(path.join("É.txt")).unwrap(),
        "edited\n"
    );

    assert!(names_on_disk(path).contains(&"É.txt".to_string()));
    assert_eq!(git(path, &["stash", "list"]), "", "stash left");
}

/// A committed link whose target does not exist is renamed by case.
#[cfg(unix)]
#[test]
fn dangling_link_renamed_by_case_keeps_its_name_and_target() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    init_repo(path);
    std::os::unix::fs::symlink("missing", path.join("link.txt")).unwrap();
    git(path, &["add", "--", "link.txt"]);
    git(path, &["commit", "-q", "-m", "second", "--", "link.txt"]);
    git(path, &["rm", "--cached", "--quiet", "link.txt"]);
    std::fs::rename(path.join("link.txt"), path.join("Link.txt")).unwrap();

    let stderr = run_hook_ok(path);

    assert!(staged_status(path).contains("D\tlink.txt"), "{stderr}");

    assert!(names_on_disk(path).contains(&"Link.txt".to_string()));
    assert_eq!(
        std::fs::read_link(path.join("Link.txt")).unwrap(),
        Path::new("missing")
    );
    assert_eq!(git(path, &["stash", "list"]), "", "stash left");
}

/// On a case-sensitive filesystem, `Notes.txt` and `notes.txt` are two files.
/// An ignored `notes.txt` is not in the untracked part of the stash, and the
/// hook must not remove it because `Notes.txt` is there under another case.
#[test]
fn separate_file_with_another_case_is_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    init_repo(path);
    std::fs::write(path.join("Notes.txt"), "Notes.txt committed\n").unwrap();
    if std::fs::read_to_string(path.join("notes.txt")).unwrap() != "notes.txt committed\n" {
        // A case-insensitive filesystem: the two names are one file.
        return;
    }
    std::fs::write(path.join(".gitignore"), "notes.txt\n").unwrap();
    git(path, &["add", "--", "Notes.txt", ".gitignore"]);
    git(
        path,
        &[
            "commit",
            "-q",
            "-m",
            "second",
            "--",
            "Notes.txt",
            ".gitignore",
        ],
    );
    git(
        path,
        &["rm", "--cached", "--quiet", "Notes.txt", "notes.txt"],
    );
    std::fs::write(path.join("notes.txt"), "MY IGNORED EDIT\n").unwrap();

    let stderr = run_hook_ok(path);

    assert_eq!(
        std::fs::read_to_string(path.join("notes.txt")).unwrap(),
        "MY IGNORED EDIT\n",
        "{stderr}"
    );
    assert_eq!(
        std::fs::read_to_string(path.join("Notes.txt")).unwrap(),
        "Notes.txt committed\n",
        "{stderr}"
    );
}
