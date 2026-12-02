//! #624 — fix-mode hooks keep their stash when a command changes a file
//! outside the staged set whose original content only the stash holds.
//!
//! Every test stages one file, prepares a file outside the staged set, runs
//! a pre-commit hook whose command changes that file, and checks the warning,
//! the stash list, and that the original content can be recovered.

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

/// Run the hook, expect success, and return the standard error.
fn run_hook_ok(dir: &Path) -> String {
    let output = run_hook(dir);
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(output.status.success(), "hook failed: {stderr}");
    stderr
}

/// The stash is kept, named in the output, and its untracked part holds the
/// original content of the untracked file.
#[test]
fn command_changing_untracked_file_keeps_stash() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ echo changed > notes.txt\n");
    std::fs::write(dir.path().join("notes.txt"), "my notes\n").unwrap();

    let stderr = run_hook_ok(dir.path());

    let stashes = stash_list(dir.path());
    assert_eq!(stashes.len(), 1, "stash must be kept: {stderr}");
    let sha = &stashes[0];
    assert!(stderr.contains(sha.as_str()), "stash not named: {stderr}");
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
/// stash, so the stash is kept.
#[test]
fn command_changing_unstaged_edit_keeps_stash() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ echo changed > tracked.txt\n");
    std::fs::write(dir.path().join("tracked.txt"), "my edit\n").unwrap();

    let stderr = run_hook_ok(dir.path());

    let stashes = stash_list(dir.path());
    assert_eq!(stashes.len(), 1, "stash must be kept: {stderr}");
    assert!(stderr.contains("tracked.txt"), "file not named: {stderr}");
    assert_eq!(
        git(
            dir.path(),
            &["show", &format!("{}:tracked.txt", stashes[0])]
        ),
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
}

/// A command that fails after it changed an outside file stops the hook in
/// fail-fast mode; the stash is still kept.
#[test]
fn fail_fast_path_keeps_stash() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ echo changed > notes.txt && false\n");
    std::fs::write(dir.path().join("notes.txt"), "my notes\n").unwrap();

    let output = run_hook(dir.path());

    assert!(!output.status.success());
    assert_eq!(stash_list(dir.path()).len(), 1);
}

/// JSON output names the kept stash.
#[test]
fn json_output_names_kept_stash() {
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
    let stashes = stash_list(dir.path());
    assert_eq!(stashes.len(), 1);
    assert_eq!(json["kept_stash"], stashes[0].as_str());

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
    invalid["kept_stash"] = serde_json::Value::from("not-a-sha");
    assert!(
        !validator.is_valid(&invalid),
        "schema accepts any kept_stash"
    );
}

/// A dangling symlink that a command points somewhere else is detected:
/// the comparison is on the link target, not on the file it points to.
#[cfg(unix)]
#[test]
fn command_retargeting_dangling_symlink_keeps_stash() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ ln -sfn other-missing link\n");
    std::os::unix::fs::symlink("missing", dir.path().join("link")).unwrap();

    let stderr = run_hook_ok(dir.path());

    let stashes = stash_list(dir.path());
    assert_eq!(stashes.len(), 1, "stash must be kept: {stderr}");
    assert_eq!(
        git(dir.path(), &["show", &format!("{}^3:link", stashes[0])]),
        "missing"
    );
}

/// A file mode change counts as a change.
#[cfg(unix)]
#[test]
fn command_changing_mode_of_untracked_file_keeps_stash() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path(), "~ chmod +x run.sh\n");
    std::fs::write(dir.path().join("run.sh"), "echo hi\n").unwrap();

    let stderr = run_hook_ok(dir.path());

    assert_eq!(
        stash_list(dir.path()).len(),
        1,
        "stash must be kept: {stderr}"
    );
}

/// A file name that is not valid UTF-8 is protected like any other.
/// macOS file systems reject such names, so this runs on Linux only.
#[cfg(target_os = "linux")]
#[test]
fn command_changing_non_utf8_untracked_file_keeps_stash() {
    use std::os::unix::ffi::OsStrExt;

    let dir = tempfile::tempdir().unwrap();
    init_repo(
        dir.path(),
        "~ for f in *.bin; do echo changed > \"$f\"; done\n",
    );
    let name = std::ffi::OsStr::from_bytes(b"caf\xe9.bin");
    std::fs::write(dir.path().join(name), "my data\n").unwrap();

    let stderr = run_hook_ok(dir.path());

    assert_eq!(
        stash_list(dir.path()).len(),
        1,
        "stash must be kept: {stderr}"
    );
}
