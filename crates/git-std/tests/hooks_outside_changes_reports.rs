//! #635 — what a fix-mode hook reports about files outside the staged set:
//! files that a command staged itself, the rule that decides when a backup
//! is saved, the JSON `backup` field, and file names that are not UTF-8.
//!
//! The general cases of #624 are in `hooks_outside_changes.rs`.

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

/// Commit `tracked.txt`, `clean.txt` and `staged.txt`, write the hook, and
/// stage a change of `staged.txt`.
fn init_repo(dir: &Path, hook_lines: &str) {
    git(dir, &["init"]);
    git(dir, &["config", "user.name", "Test"]);
    git(dir, &["config", "user.email", "test@test.com"]);
    for file in ["tracked.txt", "clean.txt", "staged.txt"] {
        std::fs::write(dir.join(file), format!("{file} committed\n")).unwrap();
    }
    git(dir, &["add", "."]);
    git(dir, &["commit", "-m", "initial"]);
    std::fs::create_dir_all(dir.join(".githooks")).unwrap();
    std::fs::write(dir.join(".githooks/pre-commit.hooks"), hook_lines).unwrap();
    std::fs::write(dir.join("staged.txt"), "staged.txt staged\n").unwrap();
    git(dir, &["add", "--", "staged.txt"]);
}

fn run_hook(dir: &Path, format: &str) -> std::process::Output {
    Command::cargo_bin("git-std")
        .unwrap()
        .args([
            "--color",
            "never",
            "hook",
            "run",
            "pre-commit",
            "--format",
            format,
        ])
        .current_dir(dir)
        .output()
        .unwrap()
}

/// Run the hook in human mode, expect success, and return the standard error.
fn run_hook_ok(dir: &Path) -> String {
    let output = run_hook(dir, "text");
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(output.status.success(), "hook failed: {stderr}");
    stderr
}

fn stash_list(dir: &Path) -> Vec<String> {
    git(dir, &["stash", "list", "--format=%H"])
        .lines()
        .map(str::to_string)
        .collect()
}

fn backup(dir: &Path) -> Option<String> {
    let output = StdCommand::new("git")
        .current_dir(dir)
        .args(["rev-parse", "--verify", "--quiet", "refs/git-std/backup"])
        .output()
        .unwrap();
    output
        .status
        .success()
        .then(|| String::from_utf8(output.stdout).unwrap().trim().to_string())
}

const NOT_STAGED: &str = "changed by a hook command but not staged";

/// A file that a command changes and stages itself is reported as staged by
/// the command, not as changed but not staged.
#[test]
fn command_staging_changed_file_reports_it_as_staged() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(
        dir.path(),
        "~ echo changed > clean.txt && git add clean.txt\n",
    );

    let stderr = run_hook_ok(dir.path());

    assert!(
        stderr.contains("warning: clean.txt: staged by a hook command"),
        "staged file not reported: {stderr}"
    );
    assert!(
        !stderr.contains(NOT_STAGED),
        "reported as not staged: {stderr}"
    );
    assert!(stash_list(dir.path()).is_empty(), "stash left: {stderr}");
    assert_eq!(backup(dir.path()), None, "unexpected backup: {stderr}");
}

/// A command that stages an untracked file without changing it is reported,
/// and no backup is saved, because the work tree still holds the content.
#[test]
fn command_staging_untracked_file_reports_it_without_backup() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ git add notes.txt\n");
    std::fs::write(dir.path().join("notes.txt"), "my notes\n").unwrap();

    let stderr = run_hook_ok(dir.path());

    assert!(
        stderr.contains("warning: notes.txt: staged by a hook command"),
        "staged file not reported: {stderr}"
    );
    assert!(
        !stderr.contains(NOT_STAGED),
        "reported as not staged: {stderr}"
    );
    assert_eq!(backup(dir.path()), None, "unexpected backup: {stderr}");
    assert!(stash_list(dir.path()).is_empty(), "stash left: {stderr}");
}

/// A command that changes and stages a file with an unstaged edit is
/// reported as staged, and the backup is still saved, because the stash
/// holds the only copy of the edit.
#[test]
fn command_staging_edited_file_saves_backup() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(
        dir.path(),
        "~ echo changed > tracked.txt && git add tracked.txt\n",
    );
    std::fs::write(dir.path().join("tracked.txt"), "my edit\n").unwrap();

    let stderr = run_hook_ok(dir.path());

    assert!(
        stderr.contains("warning: tracked.txt: staged by a hook command"),
        "staged file not reported: {stderr}"
    );
    assert!(
        !stderr.contains(NOT_STAGED),
        "reported as not staged: {stderr}"
    );
    let sha = backup(dir.path()).unwrap_or_else(|| panic!("no backup saved: {stderr}"));
    assert_eq!(
        git(dir.path(), &["show", &format!("{sha}:tracked.txt")]),
        "my edit"
    );
}

/// A command that stages an unstaged edit without changing the file is
/// reported as staged: the file is not changed, so only the index comparison
/// finds it. The work tree still holds the edit, so no backup is saved.
#[test]
fn command_staging_unchanged_edited_file_reports_it_as_staged() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ git add tracked.txt\n");
    std::fs::write(dir.path().join("tracked.txt"), "my edit\n").unwrap();

    let stderr = run_hook_ok(dir.path());

    assert!(
        stderr.contains("warning: tracked.txt: staged by a hook command"),
        "staged file not reported: {stderr}"
    );
    assert!(
        !stderr.contains(NOT_STAGED),
        "reported as not staged: {stderr}"
    );
    assert_eq!(git(dir.path(), &["show", ":tracked.txt"]), "my edit");
    assert_eq!(backup(dir.path()), None, "unexpected backup: {stderr}");
    assert!(stash_list(dir.path()).is_empty(), "stash left: {stderr}");
}

/// A command that removes a clean file from the index stages a deletion,
/// so the file is reported as staged by the command.
#[test]
fn command_removing_file_from_index_reports_it_as_staged() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ git rm --cached --quiet clean.txt\n");

    let stderr = run_hook_ok(dir.path());

    assert!(
        stderr.contains("warning: clean.txt: staged by a hook command"),
        "removed file not reported: {stderr}"
    );
    assert!(
        !stderr.contains(NOT_STAGED),
        "reported as not staged: {stderr}"
    );
}

/// A command that deletes a clean file with `git rm` stages the deletion, so
/// the file is reported as staged by the command.
#[test]
fn command_deleting_file_with_git_rm_reports_it_as_staged() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ git rm --quiet clean.txt\n");

    let stderr = run_hook_ok(dir.path());

    assert!(
        stderr.contains("warning: clean.txt: staged by a hook command"),
        "deleted file not reported: {stderr}"
    );
    assert!(
        !stderr.contains(NOT_STAGED),
        "reported as not staged: {stderr}"
    );
    assert_eq!(backup(dir.path()), None, "unexpected backup: {stderr}");
    assert!(stash_list(dir.path()).is_empty(), "stash left: {stderr}");
}

/// A submodule pointer that a command stages is a staged change, so it is
/// reported, also when the user's configuration ignores submodules in diffs.
/// The entry is written with `git update-index`, so no submodule checkout is
/// needed.
#[test]
fn command_staging_submodule_pointer_reports_it_as_staged() {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init"]);
    git(dir.path(), &["config", "diff.ignoreSubmodules", "all"]);
    init_repo(
        dir.path(),
        "~ git update-index --add --cacheinfo \"160000,$(git rev-parse HEAD),sub\"\n",
    );

    let stderr = run_hook_ok(dir.path());

    assert!(
        stderr.contains("warning: sub: staged by a hook command"),
        "submodule pointer not reported: {stderr}"
    );
}

/// A submodule pointer that a command changes without staging it is not
/// reported: the work tree comparison ignores submodules.
#[test]
fn command_moving_unstaged_submodule_pointer_gives_no_warning() {
    let upstream = tempfile::tempdir().unwrap();
    git(upstream.path(), &["init", "--quiet"]);
    git(
        upstream.path(),
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@test.com",
            "commit",
            "--quiet",
            "--allow-empty",
            "-m",
            "initial",
        ],
    );
    let dir = tempfile::tempdir().unwrap();
    init_repo(
        dir.path(),
        "~ git -C sub -c user.name=Test -c user.email=test@test.com commit --quiet --allow-empty -m moved\n",
    );
    git(
        dir.path(),
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "--quiet",
            upstream.path().to_str().unwrap(),
            "sub",
        ],
    );
    git(
        dir.path(),
        &[
            "commit",
            "--quiet",
            "-m",
            "submodule",
            "--",
            ".gitmodules",
            "sub",
        ],
    );
    let before = git(dir.path(), &["rev-parse", "HEAD:sub"]);

    let stderr = run_hook_ok(dir.path());

    assert_ne!(
        git(dir.path(), &["-C", "sub", "rev-parse", "HEAD"]),
        before,
        "the command did not move the submodule: {stderr}"
    );
    assert!(!stderr.contains("warning"), "unexpected warning: {stderr}");
}

/// The warnings for files changed but not staged come before the warnings
/// for files that a command staged. The staged file sorts first by name, so
/// a report sorted by path would fail.
#[test]
fn not_staged_warnings_come_before_staged_warnings() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(
        dir.path(),
        "~ echo changed > tracked.txt && echo changed > clean.txt && git add clean.txt\n",
    );

    let stderr = run_hook_ok(dir.path());

    let not_staged = stderr
        .find(&format!("tracked.txt: {NOT_STAGED}"))
        .unwrap_or_else(|| panic!("changed file not reported: {stderr}"));
    let staged = stderr
        .find("clean.txt: staged by a hook command")
        .unwrap_or_else(|| panic!("staged file not reported: {stderr}"));
    assert!(not_staged < staged, "wrong order: {stderr}");
}

/// The backup is saved only when the same file was both changed by a command
/// and edited by the user. An edit of one file and a change of another file
/// leave both copies outside the stash, so the stash is dropped.
#[test]
fn edit_of_one_file_and_change_of_another_saves_no_backup() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ echo changed > clean.txt\n");
    std::fs::write(dir.path().join("tracked.txt"), "my edit\n").unwrap();

    let stderr = run_hook_ok(dir.path());

    assert!(
        stderr.contains(&format!("clean.txt: {NOT_STAGED}")),
        "changed file not reported: {stderr}"
    );
    assert!(
        !stderr.contains("tracked.txt"),
        "edited file reported: {stderr}"
    );
    assert_eq!(backup(dir.path()), None, "unexpected backup: {stderr}");
    assert!(stash_list(dir.path()).is_empty(), "stash left: {stderr}");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("tracked.txt")).unwrap(),
        "my edit\n"
    );
}

/// The JSON output of a fail-fast run names the backup.
#[test]
fn fail_fast_json_output_names_backup() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ echo changed > notes.txt && false\n");
    std::fs::write(dir.path().join("notes.txt"), "my notes\n").unwrap();

    let output = run_hook(dir.path(), "json");

    assert!(!output.status.success());
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let sha = backup(dir.path()).expect("no backup saved");
    assert_eq!(json["backup"], sha.as_str(), "{json}");
    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
}

/// In JSON mode the warnings and the backup hint are not written to standard
/// error.
#[test]
fn json_output_writes_nothing_to_stderr() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(
        dir.path(),
        "~ echo changed > notes.txt && echo changed > clean.txt && git add clean.txt\n",
    );
    std::fs::write(dir.path().join("notes.txt"), "my notes\n").unwrap();

    let output = run_hook(dir.path(), "json");

    assert!(output.status.success());
    assert!(backup(dir.path()).is_some(), "no backup saved");
    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
}

/// A file name that is not valid UTF-8 is saved in the backup under its raw
/// bytes, and the restore command brings its content back.
/// macOS file systems reject such names, so this runs on Linux only.
#[cfg(target_os = "linux")]
#[test]
fn non_utf8_file_name_is_saved_as_raw_bytes() {
    use std::os::unix::ffi::OsStrExt;

    let dir = tempfile::tempdir().unwrap();
    init_repo(
        dir.path(),
        "~ for f in *.bin; do echo changed > \"$f\"; done\n",
    );
    let name = std::ffi::OsStr::from_bytes(b"caf\xe9.bin");
    std::fs::write(dir.path().join(name), "my data\n").unwrap();

    let stderr = run_hook_ok(dir.path());

    let sha = backup(dir.path()).unwrap_or_else(|| panic!("no backup saved: {stderr}"));
    let listing = StdCommand::new("git")
        .current_dir(dir.path())
        .args(["ls-tree", "-z", "--name-only", &format!("{sha}^3")])
        .output()
        .unwrap();
    // The untracked part also holds the untracked `.githooks` directory.
    assert!(
        listing
            .stdout
            .split(|byte| *byte == 0)
            .any(|name| name == b"caf\xe9.bin"),
        "raw name not in the backup: {}",
        String::from_utf8_lossy(&listing.stdout)
    );
    let restore = StdCommand::new("git")
        .current_dir(dir.path())
        .arg("restore")
        .arg(format!("--source={sha}^3"))
        .arg("--")
        .arg(name)
        .status()
        .unwrap();
    assert!(restore.success());
    assert_eq!(
        std::fs::read_to_string(dir.path().join(name)).unwrap(),
        "my data\n"
    );
}
