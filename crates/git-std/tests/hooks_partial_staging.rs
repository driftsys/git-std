//! #607 — fix-mode hooks keep unstaged edits of staged files unstaged.
//!
//! Every test stages a change, adds an unstaged edit to the same file, runs
//! the pre-commit hook and checks where the edit ends up.

use std::path::Path;
use std::process::Command as StdCommand;

use assert_cmd::Command;

/// Appends one line to every file the hook receives.
const FORMATTER: &str = "~ for f in \"$@\"; do echo formatted >> \"$f\"; done\n";
/// Succeeds and changes nothing.
const NOOP: &str = "~ true\n";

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

/// A twelve-line text, so that a one-line edit at the top and a line appended
/// at the end do not share context.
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

fn run_hook(dir: &Path) -> assert_cmd::assert::Assert {
    Command::cargo_bin("git-std")
        .unwrap()
        .args(["--color", "never", "hook", "run", "pre-commit"])
        .current_dir(dir)
        .assert()
}

fn read(dir: &Path, file: &str) -> String {
    std::fs::read_to_string(dir.join(file)).unwrap()
}

/// Content with an unstaged edit on the first line.
fn with_top_edit(content: &str) -> String {
    format!("edit\n{content}")
}

/// Stage `staged` as the content of `file`, then edit it at the top without
/// staging the edit.
fn stage_then_edit(dir: &Path, file: &str, staged: &str) {
    std::fs::write(dir.join(file), staged).unwrap();
    git(dir, &["add", "--", file]);
    std::fs::write(dir.join(file), with_top_edit(staged)).unwrap();
}

/// Everything that the hook may change: index entries, work tree status and
/// content of the given files. The stash list is checked by each test.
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

/// The staged and unstaged parts are separate after the hook: the index holds
/// `staged`, the work tree holds the edit on top of it, and `git diff` shows
/// only the edit.
fn assert_edit_unstaged(dir: &Path, file: &str, staged: &str) {
    assert_eq!(git(dir, &["show", &format!(":{file}")]), staged.trim_end());
    assert_eq!(read(dir, file), with_top_edit(staged));
    let diff = git(dir, &["diff", "--", file]);
    let changed: Vec<&str> = diff
        .lines()
        .filter(|line| {
            (line.starts_with('+') || line.starts_with('-'))
                && !line.starts_with("+++")
                && !line.starts_with("---")
        })
        .collect();
    assert_eq!(changed, ["+edit"], "git diff must show only the edit");
    assert_eq!(git(dir, &["stash", "list"]), "", "no leftover stash");
}

fn rename_with_edit(hook_line: &str, expected_staged: String) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    init_repo(path, &["old.txt"], hook_line);
    git(path, &["mv", "old.txt", "new.txt"]);
    std::fs::write(path.join("new.txt"), with_top_edit(&text("old.txt"))).unwrap();

    run_hook(path).success();

    let status = git(path, &["diff", "--cached", "--name-status"]);
    assert!(
        status.starts_with('R') && status.ends_with("old.txt\tnew.txt"),
        "still a staged rename: {status}"
    );
    assert_edit_unstaged(path, "new.txt", &expected_staged);
}

#[test]
fn rename_with_unstaged_edit_stays_unstaged_with_noop() {
    rename_with_edit(NOOP, text("old.txt"));
}

#[test]
fn rename_with_unstaged_edit_stays_unstaged_with_formatter() {
    rename_with_edit(FORMATTER, format!("{}formatted\n", text("old.txt")));
}

#[test]
fn modified_file_with_unstaged_edit_stays_unstaged() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    init_repo(path, &["a.txt"], NOOP);
    let staged = format!("{}staged\n", text("a.txt"));
    stage_then_edit(path, "a.txt", &staged);
    assert_eq!(git(path, &["status", "--porcelain", "a.txt"]), "MM a.txt");

    run_hook(path).success();

    assert_eq!(git(path, &["status", "--porcelain", "a.txt"]), "MM a.txt");
    assert_edit_unstaged(path, "a.txt", &staged);
}

#[test]
fn added_file_with_unstaged_edit_stays_unstaged() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    init_repo(path, &["a.txt"], NOOP);
    let staged = text("new.txt");
    stage_then_edit(path, "new.txt", &staged);
    assert_eq!(
        git(path, &["status", "--porcelain", "new.txt"]),
        "AM new.txt"
    );

    run_hook(path).success();

    assert_eq!(
        git(path, &["status", "--porcelain", "new.txt"]),
        "AM new.txt"
    );
    assert_edit_unstaged(path, "new.txt", &staged);
}

#[test]
fn unstaged_edit_of_an_unrelated_file_stays_unstaged() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    init_repo(path, &["a.txt", "b.txt"], FORMATTER);
    std::fs::write(path.join("a.txt"), format!("{}staged\n", text("a.txt"))).unwrap();
    git(path, &["add", "a.txt"]);
    std::fs::write(path.join("b.txt"), with_top_edit(&text("b.txt"))).unwrap();

    run_hook(path).success();

    assert_eq!(git(path, &["diff", "--name-only"]), "b.txt");
    assert_eq!(read(path, "b.txt"), with_top_edit(&text("b.txt")));
    assert_eq!(
        git(path, &["show", ":a.txt"]),
        format!("{}staged\nformatted", text("a.txt"))
    );
}

#[test]
fn formatter_output_and_unstaged_edit_do_not_overlap() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    init_repo(path, &["a.txt"], FORMATTER);
    let staged = format!("{}staged\n", text("a.txt"));
    stage_then_edit(path, "a.txt", &staged);

    run_hook(path).success();

    assert_edit_unstaged(path, "a.txt", &format!("{staged}formatted\n"));
}

#[test]
fn overlapping_change_aborts_and_restores_the_original_state() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    init_repo(path, &["a.txt"], FORMATTER);
    let staged = format!("{}staged\n", text("a.txt"));
    std::fs::write(path.join("a.txt"), &staged).unwrap();
    git(path, &["add", "a.txt"]);
    std::fs::write(path.join("a.txt"), format!("{staged}unstaged tail\n")).unwrap();
    let before = snapshot(path, &["a.txt"]);

    let assert = run_hook(path).failure();
    let stderr = String::from_utf8_lossy(&assert.get_output().stderr).to_string();

    assert_eq!(snapshot(path, &["a.txt"]), before, "state restored exactly");
    assert_eq!(
        git(path, &["stash", "list"]).lines().count(),
        1,
        "the stash is kept as a backup"
    );
    assert!(
        stderr.contains("git-std-hook-"),
        "names the recovery directory: {stderr}"
    );
    assert!(
        stderr.contains("GIT_STD_SKIP_HOOKS=1"),
        "hints the bypass: {stderr}"
    );
    let recovery = stderr
        .split_whitespace()
        .find(|word| word.contains("git-std-hook-"))
        .unwrap()
        .trim_matches(|c| c == '`' || c == '\'' || c == '.' || c == ',' || c == ';');
    assert!(
        Path::new(recovery).join("unstaged.patch").exists(),
        "patch file is kept in {recovery}"
    );
}

#[test]
fn noop_with_partial_staging_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    init_repo(path, &["a.txt"], NOOP);
    stage_then_edit(path, "a.txt", &format!("{}staged\n", text("a.txt")));
    let before = snapshot(path, &["a.txt"]);

    run_hook(path).success();

    assert_eq!(snapshot(path, &["a.txt"]), before);
    assert_eq!(git(path, &["stash", "list"]), "");
}

#[test]
fn failing_formatter_keeps_the_unstaged_edit_unstaged() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    init_repo(path, &["a.txt"], "~ false\n");
    let staged = format!("{}staged\n", text("a.txt"));
    stage_then_edit(path, "a.txt", &staged);

    run_hook(path).failure();

    assert_edit_unstaged(path, "a.txt", &staged);
}

#[test]
fn binary_file_keeps_its_unstaged_change() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    init_repo(path, &["a.txt"], NOOP);
    let staged: Vec<u8> = (0..=255u8).chain([0, 1, 2]).collect();
    let unstaged: Vec<u8> = (0..=255u8).rev().chain([0, 9]).collect();
    std::fs::write(path.join("data.bin"), &staged).unwrap();
    git(path, &["add", "data.bin"]);
    std::fs::write(path.join("data.bin"), &unstaged).unwrap();

    run_hook(path).success();

    assert_eq!(git_raw(path, &["show", ":data.bin"]), staged);
    assert_eq!(std::fs::read(path.join("data.bin")).unwrap(), unstaged);
    assert_eq!(
        git(path, &["status", "--porcelain", "data.bin"]),
        "AM data.bin"
    );
    assert_eq!(git(path, &["stash", "list"]), "");
}

/// `git stash` refuses an index with an intent-to-add entry, so fix mode
/// fails. It must fail without changing the index or the work tree, and the
/// intent-to-add entry stays.
#[test]
fn intent_to_add_entry_fails_without_changing_anything() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    init_repo(path, &["a.txt"], FORMATTER);
    stage_then_edit(path, "a.txt", &format!("{}staged\n", text("a.txt")));
    std::fs::write(path.join("ita.txt"), "intent\n").unwrap();
    git(path, &["add", "-N", "ita.txt"]);
    let before = snapshot(path, &["a.txt", "ita.txt"]);

    run_hook(path).failure();

    assert_eq!(snapshot(path, &["a.txt", "ita.txt"]), before);
    assert_eq!(
        git(path, &["status", "--porcelain", "ita.txt"]),
        " A ita.txt"
    );
}

#[test]
fn non_ascii_and_glob_names_keep_their_unstaged_edit() {
    let names = ["café.txt", "[ab].txt", "a*.txt", "b.txt"];
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    init_repo(path, &["plain.txt"], FORMATTER);
    for name in names {
        stage_then_edit(path, name, &text(name));
    }

    run_hook(path).success();

    for name in names {
        let formatted = format!("{}formatted\n", text(name));
        assert_eq!(
            git(path, &["show", &format!(":{name}")]),
            formatted.trim_end(),
            "{name}"
        );
        assert_eq!(read(path, name), with_top_edit(&formatted), "{name}");
    }
    assert_eq!(git(path, &["stash", "list"]), "");
}
