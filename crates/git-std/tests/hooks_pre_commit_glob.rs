use std::path::Path;

use assert_cmd::Command;

/// Make Git ignore the configuration of the user and of the system.
const NO_USER_CONFIG: [(&str, &str); 2] = [
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
];

#[test]
fn matching_glob_passes_all_staged_acmr_files() {
    let repo = tempfile::tempdir().expect("repository");
    init_repo(repo.path());

    std::fs::write(repo.path().join("modified.txt"), "original\n").expect("modified fixture");
    std::fs::write(repo.path().join("original.md"), "rename me\n").expect("rename fixture");
    std::fs::write(repo.path().join("unchanged.rs"), "fn same() {}\n").expect("unchanged fixture");
    std::fs::write(repo.path().join("unstaged.rs"), "fn old() {}\n").expect("unstaged fixture");
    git(
        repo.path(),
        &[
            "add",
            "modified.txt",
            "original.md",
            "unchanged.rs",
            "unstaged.rs",
        ],
    );
    git(repo.path(), &["commit", "-m", "chore: initialize"]);

    std::fs::write(repo.path().join("match.rs"), "fn main() {}\n").expect("matching addition");
    std::fs::write(repo.path().join("modified.txt"), "changed\n").expect("staged modification");
    git(repo.path(), &["mv", "original.md", "renamed.md"]);
    git(repo.path(), &["add", "match.rs", "modified.txt"]);
    std::fs::write(repo.path().join("unstaged.rs"), "fn new() {}\n").expect("unstaged edit");

    assert_eq!(
        received_files(repo.path()),
        "match.rs\nmodified.txt\nrenamed.md\n"
    );
}

#[test]
fn a_glob_that_matches_only_a_modified_file_runs_the_command() {
    let repo = tempfile::tempdir().expect("repository");
    init_repo(repo.path());
    commit_file(repo.path(), "modified.rs", "fn before() {}\n");
    std::fs::write(repo.path().join("modified.rs"), "fn after() {}\n").expect("modification");
    git(repo.path(), &["add", "modified.rs"]);
    assert_eq!(staged_status(repo.path()), "M\tmodified.rs\n");

    assert_eq!(received_files(repo.path()), "modified.rs\n");
}

/// Only the new name matches the glob.
#[test]
fn a_glob_that_matches_only_a_renamed_file_runs_the_command() {
    let repo = tempfile::tempdir().expect("repository");
    init_repo(repo.path());
    commit_file(repo.path(), "original.txt", "rename me\n");
    git(repo.path(), &["mv", "original.txt", "renamed.rs"]);
    assert_eq!(
        staged_status(repo.path()),
        "R100\toriginal.txt\trenamed.rs\n"
    );

    assert_eq!(received_files(repo.path()), "renamed.rs\n");
}

/// The old name of a renamed file does not make a command run.
#[test]
fn a_glob_that_matches_only_the_old_name_of_a_rename_skips_the_command() {
    let repo = tempfile::tempdir().expect("repository");
    init_repo(repo.path());
    commit_file(repo.path(), "original.rs", "rename me\n");
    git(repo.path(), &["mv", "original.rs", "renamed.txt"]);
    assert_eq!(
        staged_status(repo.path()),
        "R100\toriginal.rs\trenamed.txt\n"
    );
    write_hook(repo.path());

    run_pre_commit(repo.path());

    assert!(!repo.path().join("received-files").exists());
}

/// A deleted file does not make a command run.
#[test]
fn a_glob_that_matches_only_a_deleted_file_skips_the_command() {
    let repo = tempfile::tempdir().expect("repository");
    init_repo(repo.path());
    commit_file(repo.path(), "deleted.rs", "fn gone() {}\n");
    git(repo.path(), &["rm", "--quiet", "deleted.rs"]);
    std::fs::write(repo.path().join("added.txt"), "added\n").expect("addition");
    git(repo.path(), &["add", "added.txt"]);
    assert_eq!(staged_status(repo.path()), "A\tadded.txt\nD\tdeleted.rs\n");
    write_hook(repo.path());

    run_pre_commit(repo.path());

    assert!(!repo.path().join("received-files").exists());
}

/// Git reports a copy only when the source file changes in the same commit.
#[test]
fn a_glob_that_matches_only_a_copied_file_runs_the_command() {
    let repo = tempfile::tempdir().expect("repository");
    init_repo(repo.path());
    git(repo.path(), &["config", "diff.renames", "copies"]);
    commit_file(repo.path(), "source.txt", "one\ntwo\nthree\n");
    std::fs::copy(
        repo.path().join("source.txt"),
        repo.path().join("copied.rs"),
    )
    .expect("copy");
    std::fs::write(repo.path().join("source.txt"), "one\ntwo\nfour\n").expect("source change");
    git(repo.path(), &["add", "copied.rs", "source.txt"]);
    assert_eq!(
        staged_status(repo.path()),
        "C100\tsource.txt\tcopied.rs\nM\tsource.txt\n"
    );

    assert_eq!(received_files(repo.path()), "copied.rs\nsource.txt\n");
}

#[test]
fn nonmatching_staged_files_skip_command_despite_unstaged_match() {
    let repo = tempfile::tempdir().expect("repository");
    init_repo(repo.path());

    std::fs::write(repo.path().join("tracked.rs"), "fn tracked() {}\n").expect("tracked fixture");
    std::fs::write(repo.path().join("staged.txt"), "original\n").expect("staged fixture");
    git(repo.path(), &["add", "tracked.rs", "staged.txt"]);
    git(repo.path(), &["commit", "-m", "chore: initialize"]);

    std::fs::write(
        repo.path().join("tracked.rs"),
        "fn tracked() { println!(\"unstaged\"); }\n",
    )
    .expect("unstaged matching change");
    std::fs::write(repo.path().join("staged.txt"), "changed\n").expect("nonmatching change");
    git(repo.path(), &["add", "staged.txt"]);

    let hooks_dir = repo.path().join(".githooks");
    std::fs::create_dir_all(&hooks_dir).expect("hooks directory");
    std::fs::write(
        hooks_dir.join("pre-commit.hooks"),
        "touch should-not-run   *.rs\n",
    )
    .expect("pre-commit commands");

    run_pre_commit(repo.path());

    assert!(
        !repo.path().join("should-not-run").exists(),
        "an unstaged Rust change must not satisfy the pre-commit glob"
    );
}

/// Write a pre-commit command with the glob `*.rs` that saves the names that
/// it receives, one on each line.
fn write_hook(path: &Path) {
    let hooks_dir = path.join(".githooks");
    std::fs::create_dir_all(&hooks_dir).expect("hooks directory");
    std::fs::write(
        hooks_dir.join("pre-commit.hooks"),
        "printf '%s\\n' \"$@\" > received-files   *.rs\n",
    )
    .expect("pre-commit commands");
}

/// Run the command of [`write_hook`] and return the names that it received.
fn received_files(path: &Path) -> String {
    write_hook(path);
    run_pre_commit(path);
    std::fs::read_to_string(path.join("received-files")).expect("the command must run")
}

fn commit_file(path: &Path, name: &str, content: &str) {
    std::fs::write(path.join(name), content).expect("committed fixture");
    git(path, &["add", name]);
    git(path, &["commit", "-m", "chore: initialize"]);
}

fn staged_status(path: &Path) -> String {
    let output = std::process::Command::new("git")
        .args(["diff", "--cached", "--name-status"])
        .envs(NO_USER_CONFIG)
        .current_dir(path)
        .output()
        .expect("git diff");
    assert!(output.status.success());
    String::from_utf8(output.stdout).expect("UTF-8 names")
}

fn init_repo(path: &Path) {
    git(path, &["init"]);
    git(path, &["config", "user.name", "Test"]);
    git(path, &["config", "user.email", "test@test.com"]);
}

fn run_pre_commit(path: &Path) {
    Command::cargo_bin("git-std")
        .expect("git-std binary")
        .args(["--color", "never", "hook", "run", "pre-commit"])
        .envs(NO_USER_CONFIG)
        .current_dir(path)
        .assert()
        .success();
}

fn git(path: &Path, args: &[&str]) {
    let output = std::process::Command::new("git")
        .args(args)
        .envs(NO_USER_CONFIG)
        .current_dir(path)
        .output()
        .expect("git command");
    assert!(
        output.status.success(),
        "git {args:?} failed:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
