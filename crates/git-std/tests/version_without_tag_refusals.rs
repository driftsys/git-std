//! Refusals before the first release.
mod version_plan;

use std::path::Path;
use version_plan::{PLAN, command, git, json, repository, stdout};

const BROKEN: &[u8] = b"[package]\nname = \"demo\"\nversion = \"1.4.0\"\n[broken\n";

fn invalid_file(scheme: &str, name: &str, contents: &[u8]) -> tempfile::TempDir {
    let repo = repository(scheme, false, None, "feat: one");
    let dir = repo.path();
    std::fs::write(dir.join(name), contents).unwrap();
    git(dir, &["add", name]);
    git(dir, &["commit", "--amend", "--no-edit"]);
    repo
}

fn assert_refusal(dir: &Path, message: &str) {
    for query in ["--next", "--label"] {
        command(dir)
            .args(["version", query])
            .assert()
            .code(1)
            .stdout("")
            .stderr(message.to_owned());
    }
}

fn assert_file_error(scheme: &str, name: &str, contents: &[u8]) {
    let repo = invalid_file(scheme, name, contents);
    let result = command(repo.path())
        .args(["bump", "--dry-run"])
        .assert()
        .code(2);
    let error = String::from_utf8_lossy(&result.get_output().stderr);
    let message = error
        .lines()
        .find(|line| line.starts_with("error: cannot "))
        .unwrap();
    if contents == BROKEN {
        assert_eq!(
            message,
            "error: cannot write Cargo.toml: it is not a valid TOML file"
        );
    }
    assert_refusal(repo.path(), &format!("{message}\n"));
}

#[test]
fn a_version_file_that_is_not_valid_stops_next_and_label() {
    for (name, contents) in [
        ("Cargo.toml", BROKEN),
        ("package.json", br#"{"version":"1.4.0",}"#),
        ("Cargo.toml", b"\xff"),
    ] {
        assert_file_error("semver", name, contents);
    }
}

#[test]
fn a_version_file_that_is_not_valid_stops_the_patch_scheme() {
    assert_file_error("patch", "Cargo.toml", BROKEN);
}

#[test]
fn calver_does_not_read_the_version_files() {
    let repo = invalid_file("calver", "Cargo.toml", BROKEN);
    assert_eq!(stdout(repo.path(), &["version", "--label"]), "calver\n");
}

#[test]
fn a_shallow_clone_without_tags_stops_next_and_label() {
    for (scheme, suffix) in [
        ("semver", " for this branch"),
        ("patch", " for this branch"),
        ("calver", ""),
    ] {
        let origin = repository(scheme, false, Some("1.4.0"), "chore: init");
        let dir = origin.path();
        git(dir, &["tag", "v1.4.0"]);
        for message in ["feat!: big", "chore: last"] {
            git(dir, &["commit", "--allow-empty", "-m", message]);
        }
        let clone = tempfile::tempdir().unwrap();
        git(
            clone.path(),
            &[
                "clone",
                "--depth",
                "1",
                "--no-tags",
                &format!("file://{}", dir.display()),
                ".",
            ],
        );
        assert_refusal(
            clone.path(),
            &format!(
                "error: no version tag found{suffix}\n  hint: this clone is shallow, so tags and commits can be missing: fetch them with git fetch --unshallow --tags\n"
            ),
        );
    }
}

fn taken_version(message: &str) -> tempfile::TempDir {
    let repo = repository("semver", false, Some("1.4.0"), "chore: init");
    let dir = repo.path();
    git(dir, &["switch", "-c", "other"]);
    git(dir, &["commit", "--allow-empty", "-m", "chore: release"]);
    git(dir, &["tag", "v1.4.1"]);
    git(dir, &["switch", "main"]);
    git(dir, &["commit", "--allow-empty", "-m", message]);
    repo
}

#[test]
fn a_taken_version_stops_next_and_label() {
    let repo = taken_version("fix: one");
    let message = "error: tag 'v1.4.1' already exists, so this version is already released (to continue after it, commit this version in the version files first)\n";
    let result = command(repo.path())
        .args(["bump", "--dry-run"])
        .assert()
        .code(2);
    assert!(result.get_output().stderr.ends_with(message.as_bytes()));
    assert_refusal(repo.path(), message);
}

#[test]
fn no_new_version_needs_no_free_tag() {
    let repo = taken_version("chore: one");
    let dir = repo.path();
    assert_eq!(json(dir, PLAN)["status"], "skipped");
    assert_eq!(stdout(dir, &["version", "--next"]), "1.4.0\n");
    assert_eq!(stdout(dir, &["version", "--label"]), "none\n");
}
