//! #624 — fix-mode hooks save their stash as a backup when a command changes
//! a file outside the staged set whose original content only the stash holds.
//!
//! Each test stages one file, prepares files outside the staged set, runs a
//! pre-commit hook whose command changes, deletes, or leaves those files, and
//! checks the warning, the backup ref, the stash list, and, where a backup is
//! expected, that the original content can be recovered.

use std::path::Path;
use std::process::Command as StdCommand;

use assert_cmd::Command;

fn git_raw(dir: &Path, args: &[&str]) -> Vec<u8> {
    let output = StdCommand::new("git")
        .current_dir(dir)
        .args(["-c", "core.quotePath=false"])
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

fn git(dir: &Path, args: &[&str]) -> String {
    String::from_utf8_lossy(&git_raw(dir, args))
        .trim_end_matches('\n')
        .to_string()
}

/// Commit `tracked.txt` and `clean.txt`, write the hook, and stage a change of
/// `staged.txt`.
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

fn run_hook(dir: &Path) -> std::process::Output {
    Command::cargo_bin("git-std")
        .unwrap()
        .args(["--color", "never", "hook", "run", "pre-commit"])
        .current_dir(dir)
        .output()
        .unwrap()
}

fn stash_list(dir: &Path) -> Vec<String> {
    git(dir, &["stash", "list", "--format=%H"])
        .lines()
        .map(str::to_string)
        .collect()
}

const BACKUP_REF: &str = "refs/git-std/backup";

fn backup(dir: &Path) -> Option<String> {
    let output = StdCommand::new("git")
        .current_dir(dir)
        .args(["rev-parse", "--verify", "--quiet", BACKUP_REF])
        .output()
        .unwrap();
    output
        .status
        .success()
        .then(|| String::from_utf8(output.stdout).unwrap().trim().to_string())
}

/// Assert that the hook saved a backup and left the stash list empty, and
/// return the backup commit.
fn saved_backup(dir: &Path, stderr: &str) -> String {
    assert!(
        stash_list(dir).is_empty(),
        "stash left in the list: {stderr}"
    );
    backup(dir).unwrap_or_else(|| panic!("no backup saved: {stderr}"))
}

/// Run the hook, expect success, and return the standard error.
fn run_hook_ok(dir: &Path) -> String {
    let output = run_hook(dir);
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(output.status.success(), "hook failed: {stderr}");
    stderr
}

/// The backup is saved, named in the output, and its untracked part holds
/// the original content of the untracked file.
#[test]
fn command_changing_untracked_file_saves_backup() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ echo changed > notes.txt\n");
    std::fs::write(dir.path().join("notes.txt"), "my notes\n").unwrap();

    let stderr = run_hook_ok(dir.path());

    let sha = saved_backup(dir.path(), &stderr);
    assert!(stderr.contains(sha.as_str()), "backup not named: {stderr}");
    assert!(stderr.contains("notes.txt"), "file not named: {stderr}");
    // The restore command that the hint prints brings the content back.
    git(
        dir.path(),
        &["restore", &format!("--source={sha}^3"), "--", "notes.txt"],
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("notes.txt")).unwrap(),
        "my notes\n"
    );
}

/// An unstaged edit of a tracked file outside the staged set is only in the
/// stash, so the backup is saved.
#[test]
fn command_changing_unstaged_edit_saves_backup() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ echo changed > tracked.txt\n");
    std::fs::write(dir.path().join("tracked.txt"), "my edit\n").unwrap();

    let stderr = run_hook_ok(dir.path());

    let sha = saved_backup(dir.path(), &stderr);
    assert!(stderr.contains("tracked.txt"), "file not named: {stderr}");
    assert_eq!(
        git(dir.path(), &["show", &format!("{sha}:tracked.txt")]),
        "my edit"
    );
}

/// Files outside the staged set that no command touched produce no warning,
/// and the stash is dropped.
#[test]
fn untouched_outside_files_give_no_warning() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ true\n");
    std::fs::write(dir.path().join("tracked.txt"), "my edit\n").unwrap();
    std::fs::write(dir.path().join("notes.txt"), "my notes\n").unwrap();

    let stderr = run_hook_ok(dir.path());

    assert!(!stderr.contains("warning"), "unexpected warning: {stderr}");
    assert!(stash_list(dir.path()).is_empty(), "stash left: {stderr}");
    assert_eq!(backup(dir.path()), None, "unexpected backup: {stderr}");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("tracked.txt")).unwrap(),
        "my edit\n"
    );
}

/// A committed file without unstaged edits has its content in HEAD, so the
/// command's change is reported but the stash is dropped.
#[test]
fn command_changing_clean_file_warns_and_drops_stash() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ echo changed > clean.txt\n");
    std::fs::write(dir.path().join("notes.txt"), "my notes\n").unwrap();

    let stderr = run_hook_ok(dir.path());

    assert!(stderr.contains("clean.txt"), "file not named: {stderr}");
    assert!(
        !stderr.contains("notes.txt"),
        "untouched file named: {stderr}"
    );
    assert!(stash_list(dir.path()).is_empty(), "stash left: {stderr}");
    assert_eq!(backup(dir.path()), None, "unexpected backup: {stderr}");
}

/// A command that fails after it changed an outside file stops the hook in
/// fail-fast mode; the backup is still saved.
#[test]
fn fail_fast_path_saves_backup() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ echo changed > notes.txt && false\n");
    std::fs::write(dir.path().join("notes.txt"), "my notes\n").unwrap();

    let output = run_hook(dir.path());

    assert!(!output.status.success());
    saved_backup(dir.path(), &String::from_utf8_lossy(&output.stderr));
}

/// JSON output names the backup.
#[test]
fn json_output_names_backup() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ echo changed > notes.txt\n");
    std::fs::write(dir.path().join("notes.txt"), "my notes\n").unwrap();

    let output = Command::cargo_bin("git-std")
        .unwrap()
        .args(["hook", "run", "pre-commit", "--format", "json"])
        .current_dir(dir.path())
        .output()
        .unwrap();

    assert!(output.status.success());
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let sha = saved_backup(dir.path(), "");
    assert_eq!(json["backup"], sha.as_str());

    let schema_path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas/v1/cli/hook-run.schema.json");
    let schema: serde_json::Value =
        serde_json::from_slice(&std::fs::read(schema_path).unwrap()).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    assert!(
        validator.is_valid(&json),
        "output does not match schema: {json}"
    );
    let mut invalid = json.clone();
    invalid["backup"] = serde_json::Value::from("not-a-sha");
    assert!(!validator.is_valid(&invalid), "schema accepts any backup");
}

/// A dangling symlink that a command points somewhere else is detected:
/// the comparison is on the link target, not on the file it points to.
#[cfg(unix)]
#[test]
fn command_retargeting_dangling_symlink_saves_backup() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ ln -sfn other-missing link\n");
    std::os::unix::fs::symlink("missing", dir.path().join("link")).unwrap();

    let stderr = run_hook_ok(dir.path());

    let sha = saved_backup(dir.path(), &stderr);
    assert_eq!(
        git(dir.path(), &["show", &format!("{sha}^3:link")]),
        "missing"
    );
}

/// A file mode change counts as a change.
#[cfg(unix)]
#[test]
fn command_changing_mode_of_untracked_file_saves_backup() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ chmod +x run.sh\n");
    std::fs::write(dir.path().join("run.sh"), "echo hi\n").unwrap();

    let stderr = run_hook_ok(dir.path());

    saved_backup(dir.path(), &stderr);
}

/// A file name that is not valid UTF-8 is protected like any other.
/// macOS file systems reject such names, so this runs on Linux only.
#[cfg(target_os = "linux")]
#[test]
fn command_changing_non_utf8_untracked_file_saves_backup() {
    use std::os::unix::ffi::OsStrExt;

    let dir = tempfile::tempdir().unwrap();
    init_repo(
        dir.path(),
        "~ for f in *.bin; do echo changed > \"$f\"; done\n",
    );
    let name = std::ffi::OsStr::from_bytes(b"caf\xe9.bin");
    std::fs::write(dir.path().join(name), "my data\n").unwrap();

    let stderr = run_hook_ok(dir.path());

    saved_backup(dir.path(), &stderr);
}

/// Repeated runs do not add an entry to the stash list on every run: each backup moves
/// the backup ref, and the reflog keeps the earlier one.
#[test]
fn repeated_runs_keep_earlier_backups_in_reflog() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ echo changed > notes.txt\n");
    std::fs::write(dir.path().join("notes.txt"), "first notes\n").unwrap();
    let first_stderr = run_hook_ok(dir.path());
    let first = saved_backup(dir.path(), &first_stderr);
    std::fs::write(dir.path().join("notes.txt"), "second notes\n").unwrap();

    let stderr = run_hook_ok(dir.path());

    let second = saved_backup(dir.path(), &stderr);
    assert_ne!(first, second);
    let reflog = git(dir.path(), &["reflog", "--format=%H", BACKUP_REF]);
    assert_eq!(
        reflog.lines().collect::<Vec<_>>(),
        [second.as_str(), first.as_str()]
    );
    assert_eq!(
        git(dir.path(), &["show", &format!("{first}^3:notes.txt")]),
        "first notes"
    );
}

/// A command that deletes an untracked file changes it: the backup holds the
/// content and the warning names the file.
#[test]
fn command_deleting_untracked_file_saves_backup() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ rm notes.txt\n");
    std::fs::write(dir.path().join("notes.txt"), "my notes\n").unwrap();

    let stderr = run_hook_ok(dir.path());

    let sha = saved_backup(dir.path(), &stderr);
    assert!(
        stderr.contains("notes.txt: changed by a hook command but not staged"),
        "file not named: {stderr}"
    );
    assert_eq!(
        git(dir.path(), &["show", &format!("{sha}^3:notes.txt")]),
        "my notes"
    );
}

/// A command that deletes a tracked file with an unstaged edit changes it:
/// the backup holds the edit and the warning names the file.
#[test]
fn command_deleting_edited_tracked_file_saves_backup() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ rm tracked.txt\n");
    std::fs::write(dir.path().join("tracked.txt"), "my edit\n").unwrap();

    let stderr = run_hook_ok(dir.path());

    let sha = saved_backup(dir.path(), &stderr);
    assert!(
        stderr.contains("tracked.txt: changed by a hook command but not staged"),
        "file not named: {stderr}"
    );
    assert_eq!(
        git(dir.path(), &["show", &format!("{sha}:tracked.txt")]),
        "my edit"
    );
}

/// A formatter that changes only the staged file is the expected use: no
/// warning and no backup, although an outside file exists.
#[test]
fn command_changing_only_staged_file_gives_no_warning() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ echo formatted >> staged.txt\n");
    std::fs::write(dir.path().join("notes.txt"), "my notes\n").unwrap();
    std::fs::write(dir.path().join("tracked.txt"), "my edit\n").unwrap();

    let stderr = run_hook_ok(dir.path());

    assert!(!stderr.contains("warning"), "unexpected warning: {stderr}");
    assert!(stash_list(dir.path()).is_empty(), "stash left: {stderr}");
    assert_eq!(backup(dir.path()), None, "unexpected backup: {stderr}");
    assert_eq!(
        git(dir.path(), &["show", ":staged.txt"]),
        "staged.txt staged\nformatted"
    );
}

/// The target of a staged rename is a staged path, so a command that changes
/// it gives no warning, although the stash holds it as an untracked file.
#[test]
fn command_changing_rename_target_gives_no_warning() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ echo formatted >> renamed.txt\n");
    git(dir.path(), &["mv", "clean.txt", "renamed.txt"]);

    let stderr = run_hook_ok(dir.path());

    assert!(!stderr.contains("warning"), "unexpected warning: {stderr}");
    assert!(stash_list(dir.path()).is_empty(), "stash left: {stderr}");
    assert_eq!(backup(dir.path()), None, "unexpected backup: {stderr}");
    let status = git(dir.path(), &["diff", "--cached", "--name-status"]);
    assert!(
        status.contains("clean.txt\trenamed.txt"),
        "rename must stay staged: {status}"
    );
}

/// `diff.relative=true` lists paths relative to the current directory, so the
/// comparison pins `--no-relative`. The hook runs in a subdirectory and a
/// command changes a file above it.
#[test]
fn relative_diff_setting_does_not_hide_changes() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ echo changed > ../notes.txt\n");
    git(dir.path(), &["config", "diff.relative", "true"]);
    std::fs::create_dir(dir.path().join("sub")).unwrap();
    std::fs::write(dir.path().join("notes.txt"), "my notes\n").unwrap();

    let stderr = run_hook_ok(&dir.path().join("sub"));

    saved_backup(dir.path(), &stderr);
    assert!(
        stderr.contains("notes.txt: changed by a hook command but not staged"),
        "file not named: {stderr}"
    );
}

/// With `diff.relative=true`, an unstaged edit of a tracked file above the
/// current directory is still compared, and still saved in a backup.
#[test]
fn relative_diff_setting_does_not_hide_tracked_edits() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ echo changed > ../tracked.txt\n");
    git(dir.path(), &["config", "diff.relative", "true"]);
    std::fs::create_dir(dir.path().join("sub")).unwrap();
    std::fs::write(dir.path().join("tracked.txt"), "my edit\n").unwrap();

    let stderr = run_hook_ok(&dir.path().join("sub"));

    let sha = saved_backup(dir.path(), &stderr);
    assert_eq!(
        git(dir.path(), &["show", &format!("{sha}:tracked.txt")]),
        "my edit"
    );
}

/// With `diff.autoRefreshIndex=false`, `git diff` lists every file whose
/// modification time differs from the index. The comparison pins the setting,
/// so a file that only a touch changed gives no warning.
#[test]
fn disabled_index_refresh_does_not_report_touched_files() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ touch -t 202001010000 clean.txt\n");
    git(dir.path(), &["config", "diff.autoRefreshIndex", "false"]);
    std::fs::write(dir.path().join("notes.txt"), "my notes\n").unwrap();

    let stderr = run_hook_ok(dir.path());

    assert!(!stderr.contains("warning"), "unexpected warning: {stderr}");
    assert!(stash_list(dir.path()).is_empty(), "stash left: {stderr}");
    assert_eq!(backup(dir.path()), None, "unexpected backup: {stderr}");
}
