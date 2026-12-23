//! #607 — failure paths of the fix-mode handling of unstaged edits.
//!
//! The hook must never lose a change: on every failure it restores the staged
//! files, keeps the stash that holds the original work tree, and names the
//! recovery directory.

use std::path::Path;
#[cfg(unix)]
use std::path::PathBuf;
use std::process::Command as StdCommand;

use assert_cmd::Command;

const FORMATTER: &str = "~ for f in \"$@\"; do echo formatted >> \"$f\"; done\n";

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

fn text(name: &str) -> String {
    (1..=12).map(|n| format!("{name} line {n}\n")).collect()
}

fn init_repo(dir: &Path, files: &[&str], hook_line: &str) {
    git(dir, &["init"]);
    git(dir, &["config", "user.name", "Test"]);
    git(dir, &["config", "user.email", "test@test.com"]);
    for file in files {
        std::fs::write(dir.join(file), text(file)).unwrap();
        git(dir, &["add", "--", file]);
    }
    git(dir, &["commit", "-m", "initial"]);
    std::fs::create_dir_all(dir.join(".githooks")).unwrap();
    std::fs::write(dir.join(".githooks/pre-commit.hooks"), hook_line).unwrap();
}

/// Run the hook, with `tools` first in `PATH` when given.
fn run_hook(dir: &Path, tools: Option<&Path>) -> assert_cmd::assert::Assert {
    let mut command = Command::cargo_bin("git-std").unwrap();
    command
        .args(["--color", "never", "hook", "run", "pre-commit"])
        .current_dir(dir);
    if let Some(tools) = tools {
        let path = format!("{}:{}", tools.display(), std::env::var("PATH").unwrap());
        command.env("PATH", path);
    }
    command.assert()
}

/// A `git` wrapper that fails when its arguments start with `prefix`.
#[cfg(unix)]
fn failing_git(prefix: &str) -> tempfile::TempDir {
    use std::os::unix::fs::PermissionsExt;

    let tools = tempfile::tempdir().unwrap();
    let real_git = String::from_utf8(
        StdCommand::new("sh")
            .args(["-c", "command -v git"])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    let wrapper = tools.path().join("git");
    std::fs::write(
        &wrapper,
        format!(
            "#!/bin/sh\ncase \"$*\" in \"{prefix}\"*) echo 'simulated failure' >&2; exit 1;; esac\nexec {} \"$@\"\n",
            real_git.trim()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
    tools
}

fn stage_then_append(dir: &Path, file: &str, staged: &str) {
    std::fs::write(dir.join(file), staged).unwrap();
    git(dir, &["add", "--", file]);
    std::fs::write(dir.join(file), format!("{staged}unstaged tail\n")).unwrap();
}

fn snapshot(dir: &Path, files: &[&str]) -> Vec<String> {
    let mut parts = vec![
        git(dir, &["ls-files", "--stage"]),
        git(dir, &["status", "--porcelain", "--", ":!.githooks"]),
    ];
    for file in files {
        let content = std::fs::read(dir.join(file)).unwrap();
        parts.push(format!("{file}: {content:?}"));
    }
    parts
}

fn stderr_of(assert: &assert_cmd::assert::Assert) -> String {
    String::from_utf8_lossy(&assert.get_output().stderr).to_string()
}

/// Recovery directories that the hook left in the Git directory.
#[cfg(unix)]
fn recovery_dirs(dir: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir.join(".git"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("git-std-hook-")
        })
        .collect();
    found.sort();
    found
}

/// A formatter that also rewrites a tracked file outside the staged set, plus
/// an overlap with the unstaged edit of the staged file.
#[test]
fn abort_keeps_the_stash_that_holds_files_outside_the_staged_set() {
    let hook_line = format!("{}~ echo overwritten > other.txt\n", FORMATTER);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    init_repo(path, &["a.txt", "other.txt"], &hook_line);
    stage_then_append(path, "a.txt", &format!("{}staged\n", text("a.txt")));
    let mine = format!("mine\n{}", text("other.txt"));
    std::fs::write(path.join("other.txt"), &mine).unwrap();
    let before = snapshot(path, &["a.txt"]);

    let assert = run_hook(path, None).failure();
    let stderr = stderr_of(&assert);

    assert_eq!(snapshot(path, &["a.txt"]), before, "staged file restored");
    assert_eq!(git(path, &["stash", "list"]).lines().count(), 1, "{stderr}");
    assert_eq!(git(path, &["show", "stash@{0}:other.txt"]), mine.trim_end());
    let sha = git(path, &["rev-parse", "stash@{0}"]);
    assert!(stderr.contains(&sha), "names the stash: {stderr}");
    assert!(stderr.contains("git stash show -p"), "hints: {stderr}");
    assert!(
        stderr.contains("git-std-hook-"),
        "names the directory: {stderr}"
    );
    assert!(
        !stderr.contains("are restored"),
        "no full-restore claim: {stderr}"
    );
}

/// `git checkout-index` fails during the restore, so the staged files cannot
/// be put back. Nothing may be lost: the stash stays and the patch is kept.
#[cfg(unix)]
#[test]
fn failed_restore_keeps_the_stash_and_the_patch() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    init_repo(path, &["a.txt"], FORMATTER);
    stage_then_append(path, "a.txt", &format!("{}staged\n", text("a.txt")));
    let tools = failing_git("checkout-index");

    let assert = run_hook(path, Some(tools.path())).failure();
    let stderr = stderr_of(&assert);

    assert_eq!(git(path, &["stash", "list"]).lines().count(), 1, "{stderr}");
    assert!(stderr.contains("failed to restore"), "{stderr}");
    let dirs = recovery_dirs(path);
    assert_eq!(dirs.len(), 1, "{dirs:?}");
    let patch = std::fs::read_to_string(dirs[0].join("unstaged.patch")).unwrap();
    assert!(patch.contains("+unstaged tail"), "{patch}");
    assert!(stderr.contains(&dirs[0].display().to_string()), "{stderr}");
}

/// The stash fails after the rename target was unstaged. The hook must not
/// stage the unstaged edit of the target while it undoes its changes.
#[cfg(unix)]
#[test]
fn setup_failure_restores_a_rename_with_an_unstaged_edit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    init_repo(path, &["old.txt"], FORMATTER);
    git(path, &["mv", "old.txt", "new.txt"]);
    std::fs::write(path.join("new.txt"), format!("edit\n{}", text("old.txt"))).unwrap();
    let before = snapshot(path, &["new.txt"]);
    let tools = failing_git("stash");

    let assert = run_hook(path, Some(tools.path())).failure();
    let stderr = stderr_of(&assert);

    assert_eq!(snapshot(path, &["new.txt"]), before, "{stderr}");
    assert_eq!(git(path, &["stash", "list"]), "");
    assert!(stderr.contains("git-std-hook-"), "{stderr}");
}

/// The restore keeps executable bits and symlinks of the index.
#[cfg(unix)]
#[test]
fn restore_keeps_executable_bits_and_symlinks() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    init_repo(path, &["a.txt"], FORMATTER);
    std::fs::write(path.join("run.sh"), "#!/bin/sh\n").unwrap();
    std::fs::set_permissions(path.join("run.sh"), std::fs::Permissions::from_mode(0o755)).unwrap();
    std::os::unix::fs::symlink("a.txt", path.join("link")).unwrap();
    git(path, &["add", "run.sh", "link"]);
    stage_then_append(path, "a.txt", &format!("{}staged\n", text("a.txt")));
    let before = snapshot(path, &["a.txt"]);
    assert!(before[0].contains("100755") && before[0].contains("120000"));

    run_hook(path, None).failure();

    assert_eq!(snapshot(path, &["a.txt"]), before);
    let mode = std::fs::metadata(path.join("run.sh"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o111, 0o111, "work tree executable bit");
    assert_eq!(
        std::fs::read_link(path.join("link")).unwrap(),
        Path::new("a.txt"),
        "symlink target"
    );
}

/// JSON output carries the stash that the hook kept after a setup failure.
#[cfg(unix)]
#[test]
fn json_failure_names_the_kept_stash() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    init_repo(path, &["a.txt"], FORMATTER);
    stage_then_append(path, "a.txt", &format!("{}staged\n", text("a.txt")));
    let tools = failing_git("stash apply");
    let path_env = format!(
        "{}:{}",
        tools.path().display(),
        std::env::var("PATH").unwrap()
    );

    let output = Command::cargo_bin("git-std")
        .unwrap()
        .args(["hook", "run", "pre-commit", "--format", "json"])
        .env("PATH", path_env)
        .current_dir(path)
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(2));
    let document: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let message = document["diagnostics"][0]["message"].as_str().unwrap();
    let sha = git(path, &["rev-parse", "stash@{0}"]);
    assert!(message.contains(&sha), "{message}");
    assert!(message.contains("git-std-hook-"), "{message}");
}

/// Git settings must not change the saved patch: a text conversion driver, a
/// zero context, other prefixes, quoting, and colour.
#[test]
fn diff_configuration_does_not_change_the_saved_patch() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    init_repo(path, &["a.txt"], FORMATTER);
    std::fs::write(path.join(".gitattributes"), "a.txt diff=upper\n").unwrap();
    for (key, value) in [
        ("diff.upper.textconv", "tr a-z A-Z"),
        ("diff.context", "0"),
        ("diff.noprefix", "true"),
        ("diff.mnemonicPrefix", "true"),
        ("diff.suppressBlankEmpty", "true"),
        ("core.quotePath", "false"),
        ("color.diff", "always"),
        ("color.ui", "always"),
    ] {
        git(path, &["config", key, value]);
    }
    let staged = format!("{}staged\n", text("a.txt"));
    std::fs::write(path.join("a.txt"), &staged).unwrap();
    git(path, &["add", "a.txt"]);
    let edited = format!("edit\n{staged}");
    std::fs::write(path.join("a.txt"), &edited).unwrap();

    run_hook(path, None).success();

    let formatted = format!("{staged}formatted\n");
    assert_eq!(git(path, &["show", ":a.txt"]), formatted.trim_end());
    assert_eq!(
        std::fs::read_to_string(path.join("a.txt")).unwrap(),
        format!("edit\n{formatted}")
    );
    assert_eq!(git(path, &["stash", "list"]), "");
}
