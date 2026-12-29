//! Differences between planning a root release and running the bump.
#[path = "version_configuration/project.rs"]
mod project;
mod version_plan;

use predicates::prelude::Predicate;
use project::project;
use std::{fs, path::Path};
use version_plan::{PLAN, command, git, json, repository, stdout};

fn package_release() -> tempfile::TempDir {
    let repo = repository("semver", true, None, "chore: init");
    let dir = repo.path();
    git(dir, &["tag", "v1.0.0"]);
    git(dir, &["tag", "core@0.3.0"]);
    fs::write(dir.join("crates/core/change"), "change").unwrap();
    git(dir, &["add", "."]);
    git(dir, &["commit", "-qm", "fix: core"]);
    repo
}

fn root_ignores_package_stop(dir: &Path, message: &str) {
    command(dir)
        .args(PLAN)
        .assert()
        .code(2)
        .stdout(predicates::str::contains(message.to_owned()));
    assert_eq!(stdout(dir, &["version", "--next"]), "1.0.1\n");
}

#[test]
fn root_ignores_invalid_package_manifest() {
    let repo = package_release();
    fs::write(repo.path().join("crates/core/Cargo.toml"), "[broken").unwrap();
    git(repo.path(), &["commit", "-qam", "fix: change manifest"]);
    root_ignores_package_stop(repo.path(), "cannot write crates/core/Cargo.toml");
}

fn tag_on_other_branch(dir: &Path, tag: &str) {
    git(dir, &["checkout", "-qb", "other", "HEAD^"]);
    git(dir, &["commit", "--allow-empty", "-qm", "fix: other"]);
    git(dir, &["tag", tag]);
    git(dir, &["checkout", "-q", "main"]);
}

#[test]
fn root_ignores_existing_package_tag() {
    let repo = package_release();
    tag_on_other_branch(repo.path(), "core@0.3.1");
    root_ignores_package_stop(repo.path(), "tag 'core@0.3.1' already exists");
}

#[test]
fn empty_monorepo_stops_without_a_release() {
    let untagged = repository("semver", false, None, "chore: init");
    fs::write(untagged.path().join(".git-std.toml"), "monorepo=true").unwrap();
    for repo in [
        untagged,
        project("calver", true, "idle"),
        project("patch", true, "idle"),
    ] {
        command(repo.path())
            .args(["version", "--next"])
            .assert()
            .code(1)
            .stdout("")
            .stderr(predicates::str::contains(
                "monorepo = true but no packages found",
            ));
    }
}

fn bare_repository(scheme: &str) -> tempfile::TempDir {
    let source = repository(scheme, false, None, "fix: init");
    let bare = tempfile::tempdir().unwrap();
    git(
        source.path(),
        &["clone", "--bare", ".", bare.path().to_str().unwrap()],
    );
    fs::copy(
        source.path().join(".git-std.toml"),
        bare.path().join(".git-std.toml"),
    )
    .unwrap();
    bare
}

#[test]
fn bare_calver_without_tag_prints_first_version() {
    let repo = bare_repository("calver");
    let version = stdout(repo.path(), &["version", "--next"]);
    assert!(
        predicates::str::is_match(r"^[0-9]{4}\.([1-9]|1[012])\.0\n$")
            .unwrap()
            .eval(&version),
        "{version}"
    );
}

#[test]
fn bare_semver_and_patch_without_tag_require_work_tree() {
    for scheme in ["semver", "patch"] {
        command(bare_repository(scheme).path())
            .env("LC_ALL", "C")
            .args(["version", "--next"])
            .assert()
            .code(1)
            .stdout("")
            .stderr("error: fatal: this operation must be run in a work tree\n");
    }
}

#[test]
fn bare_calver_without_tag_checks_patterns() {
    let repo = bare_repository("calver");
    fs::write(
        repo.path().join(".git-std.toml"),
        "scheme='calver'\n[[version_files]]\npath='VERSION'\nregex='('",
    )
    .unwrap();
    command(repo.path())
        .args(["version", "--next"])
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicates::str::contains("invalid regex"));
}

#[test]
fn json_reports_missing_tag_before_empty_monorepo() {
    let repo = project("semver", false, "empty");
    let output = command(repo.path())
        .args(["version", "--format", "json"])
        .assert()
        .code(2);
    let doc: serde_json::Value = serde_json::from_slice(&output.get_output().stdout).unwrap();
    assert_eq!(doc["diagnostics"][0]["code"], "GITSTD-VERSION-NO-TAG");
}

fn tagged(prefix: &str) -> tempfile::TempDir {
    let repo = repository("semver", false, None, "chore: init");
    let dir = repo.path();
    git(dir, &["tag", &format!("{prefix}1.0.0")]);
    fs::write(
        dir.join(".git-std.toml"),
        format!("[versioning]\ntag_prefix='{prefix}'\n"),
    )
    .unwrap();
    git(dir, &["commit", "--allow-empty", "-qam", "fix: one"]);
    repo
}

#[test]
fn collision_uses_configured_prefix() {
    let repo = tagged("rel-");
    tag_on_other_branch(repo.path(), "rel-1.0.1");
    command(repo.path())
        .args(["version", "--next"])
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicates::str::contains("tag 'rel-1.0.1' already exists"));
}

#[cfg(unix)]
#[test]
fn linked_directory_stops_next() {
    let repo = tagged("v");
    let dir = repo.path();
    fs::create_dir(dir.join("real")).unwrap();
    fs::write(dir.join("real/app.txt"), "version 1.0.0\n").unwrap();
    std::os::unix::fs::symlink("real", dir.join("link")).unwrap();
    fs::write(
        dir.join(".git-std.toml"),
        "[[version_files]]\npath='link/app.txt'\nregex='version (\\S+)'\n",
    )
    .unwrap();
    command(dir)
        .args(["version", "--next"])
        .assert()
        .code(1)
        .stdout("")
        .stderr("error: cannot update link/app.txt: symbolic link\n");
}

#[test]
fn json_preserves_describe_on_tag_collision() {
    let repo = tagged("v");
    let dir = repo.path();
    tag_on_other_branch(dir, "v1.0.1");
    let describe = stdout(dir, &["version", "--describe"]);
    let doc = json(dir, &["version", "--describe", "--format", "json"]);
    assert_eq!(doc["diagnostics"][0]["code"], "GITSTD-BUMP-PLAN");
    assert_eq!(doc["describe"], describe.trim());
}

#[cfg(unix)]
#[test]
fn unreadable_changelog_does_not_stop_next() {
    use std::os::unix::fs::PermissionsExt;
    let repo = tagged("v");
    let path = repo.path().join("CHANGELOG.md");
    fs::write(&path, "# Changes").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    assert!(fs::read(path).is_err());
    assert_eq!(stdout(repo.path(), &["version", "--next"]), "1.0.1\n");
}
