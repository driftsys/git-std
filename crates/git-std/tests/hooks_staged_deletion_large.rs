//! #641 — a fix-mode pre-commit hook handles a staged deletion of a directory
//! with more paths than a command line can hold.
//!
//! `git rm -r --cached` stages the deletion and keeps the files. The hook
//! gives every path to Git, and an argument list that is too long made Git
//! fail with "Argument list too long".

use std::path::Path;
use std::process::Command as StdCommand;

use assert_cmd::Command;

/// More than 2 MiB of path names, above the argument limit of Linux and macOS.
const FILE_COUNT: usize = 11_000;
const NAME_LENGTH: usize = 200;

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

fn file_name(index: usize) -> String {
    format!("{index:0>width$}.txt", width = NAME_LENGTH)
}

#[test]
fn large_staged_directory_deletion_stays_staged_and_kept_on_disk() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    git(path, &["init"]);
    git(path, &["config", "user.name", "Test"]);
    git(path, &["config", "user.email", "test@test.com"]);
    std::fs::create_dir(path.join("bulk")).unwrap();
    for index in 0..FILE_COUNT {
        std::fs::write(path.join("bulk").join(file_name(index)), "bulk\n").unwrap();
    }
    std::fs::write(path.join("staged.txt"), "committed\n").unwrap();
    git(path, &["add", "."]);
    git(path, &["commit", "-q", "-m", "initial"]);
    std::fs::create_dir_all(path.join(".githooks")).unwrap();
    std::fs::write(path.join(".githooks/pre-commit.hooks"), "~ true\n").unwrap();
    std::fs::write(path.join("staged.txt"), "staged\n").unwrap();
    git(path, &["add", "--", "staged.txt"]);
    git(path, &["rm", "-r", "-q", "--cached", "bulk"]);

    let output = Command::cargo_bin("git-std")
        .unwrap()
        .args(["--color", "never", "hook", "run", "pre-commit"])
        .current_dir(path)
        .output()
        .unwrap();

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "hook failed: {stderr}");
    let status = git(path, &["diff", "--cached", "--name-status", "-z"]);
    assert_eq!(status.matches("D\0bulk/").count(), FILE_COUNT);
    assert!(status.contains("M\0staged.txt"), "{status}");
    assert_eq!(
        std::fs::read_dir(path.join("bulk")).unwrap().count(),
        FILE_COUNT
    );
    assert_eq!(git(path, &["stash", "list"]), "");
}
