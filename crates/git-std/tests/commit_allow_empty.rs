use std::path::Path;

use assert_cmd::Command;

/// Helper: run a git command and return stdout.
fn git(dir: &Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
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
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

/// Helper: get HEAD commit message.
fn head_message(dir: &Path) -> String {
    git(dir, &["log", "-1", "--format=%B"]).trim().to_string()
}

/// Helper: count commits in repo.
fn commit_count(dir: &Path) -> usize {
    let output = git(dir, &["rev-list", "--count", "HEAD"]);
    output.parse().unwrap()
}

/// Helper: initialise a git repo with one committed file (for commit tests).
fn init_commit_repo(dir: &Path) {
    git(dir, &["init"]);
    git(dir, &["config", "user.name", "Test"]);
    git(dir, &["config", "user.email", "test@test.com"]);

    std::fs::write(dir.join("hello.txt"), "hello").unwrap();
    git(dir, &["add", "hello.txt"]);
    git(dir, &["commit", "-m", "chore: init"]);
}

/// Run `git std commit` in `dir` with the given arguments.
fn std_commit(dir: &Path, args: &[&str]) -> assert_cmd::assert::Assert {
    Command::cargo_bin("git-std")
        .unwrap()
        .current_dir(dir)
        .arg("commit")
        .args(args)
        .assert()
}

#[test]
fn commit_allow_empty_creates_empty_commit() {
    let dir = tempfile::tempdir().unwrap();
    init_commit_repo(dir.path());
    let before = commit_count(dir.path());

    std_commit(
        dir.path(),
        &[
            "--type",
            "fix",
            "--scope",
            "deps",
            "-m",
            "update libssl",
            "--allow-empty",
        ],
    )
    .success();

    assert_eq!(commit_count(dir.path()), before + 1);
    assert_eq!(
        git(dir.path(), &["diff-tree", "--no-commit-id", "-r", "HEAD"]),
        ""
    );
    assert_eq!(head_message(dir.path()), "fix(deps): update libssl");
}

#[test]
fn commit_without_allow_empty_fails_when_nothing_staged() {
    let dir = tempfile::tempdir().unwrap();
    init_commit_repo(dir.path());
    let before = commit_count(dir.path());

    std_commit(
        dir.path(),
        &["--type", "fix", "--scope", "deps", "-m", "update libssl"],
    )
    .failure();

    assert_eq!(commit_count(dir.path()), before);
}

#[test]
fn commit_allow_empty_with_staged_files_commits_them() {
    let dir = tempfile::tempdir().unwrap();
    init_commit_repo(dir.path());
    std::fs::write(dir.path().join("new.txt"), "new").unwrap();
    git(dir.path(), &["add", "new.txt"]);

    std_commit(
        dir.path(),
        &["--type", "fix", "-m", "add file", "--allow-empty"],
    )
    .success();

    assert_eq!(
        git(
            dir.path(),
            &["diff-tree", "--no-commit-id", "-r", "--name-only", "HEAD"]
        ),
        "new.txt"
    );
}

#[test]
fn commit_allow_empty_amend() {
    let dir = tempfile::tempdir().unwrap();
    init_commit_repo(dir.path());
    std_commit(
        dir.path(),
        &["--type", "fix", "-m", "original", "--allow-empty"],
    )
    .success();
    let before = commit_count(dir.path());

    std_commit(
        dir.path(),
        &[
            "--amend",
            "--allow-empty",
            "--type",
            "fix",
            "-m",
            "corrected",
        ],
    )
    .success();

    assert_eq!(head_message(dir.path()), "fix: corrected");
    assert_eq!(commit_count(dir.path()), before);
}

#[test]
fn commit_allow_empty_through_pre_commit_fix_hook() {
    let dir = tempfile::tempdir().unwrap();
    init_commit_repo(dir.path());
    let hooks_dir = dir.path().join(".githooks");
    std::fs::create_dir(&hooks_dir).unwrap();
    std::fs::write(hooks_dir.join("pre-commit.hooks"), "~ touch .hook-ran\n").unwrap();
    let binary = Command::cargo_bin("git-std")
        .unwrap()
        .get_program()
        .to_owned();
    let shim_path = hooks_dir.join("pre-commit");
    std::fs::write(
        &shim_path,
        format!(
            "#!/bin/sh\nexec \"{}\" hook run pre-commit -- \"$@\"\n",
            binary.to_string_lossy()
        ),
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&shim_path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    git(dir.path(), &["config", "core.hooksPath", ".githooks"]);
    // Unstaged change to a tracked file; the index stays empty.
    std::fs::write(dir.path().join("hello.txt"), "modified").unwrap();
    let before = commit_count(dir.path());

    std_commit(
        dir.path(),
        &["--type", "fix", "-m", "update libssl", "--allow-empty"],
    )
    .success();

    assert!(
        dir.path().join(".hook-ran").exists(),
        "the pre-commit fix command should have run"
    );
    assert_eq!(commit_count(dir.path()), before + 1);
    assert_eq!(
        git(dir.path(), &["diff-tree", "--no-commit-id", "-r", "HEAD"]),
        "",
        "the unstaged change must not be committed"
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("hello.txt")).unwrap(),
        "modified"
    );
    assert_eq!(git(dir.path(), &["stash", "list"]), "");
}
