pub mod shallow_support;
use shallow_support::*;
use tempfile::TempDir;

const WRITE: &[&str] = &["changelog", "--range", "v1.3.0..v1.4.0", "--write"];
const GENERATED: &str = "# Changelog\n\n## Unreleased (2026-12-28)\n\n- Keep this\n";

fn full_stops(repo: &TempDir) {
    run(repo.path(), &["changelog", "--full"])
        .code(1)
        .stderr(predicates::str::contains(
            "history of this branch is not complete",
        ));
}

#[test]
fn full_needs_head_without_tags() {
    full_stops(&clone(&origin("semver"), &["--depth", "4", "--no-tags"]));
}

#[test]
fn full_needs_an_older_side_tag() {
    let source = origin("semver");
    let dir = source.path();
    git(dir, &["switch", "-c", "side", "HEAD~3"]);
    commit(dir, "side", "feat: earlier");
    let date = "2001-01-01T00:00:00Z";
    assert_cmd::Command::new("git")
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_COMMITTER_DATE", date)
        .env("GIT_AUTHOR_DATE", date)
        .args(["commit", "--allow-empty", "-m", "fix: later"])
        .assert()
        .success();
    git(dir, &["tag", "v0.9.0"]);
    git(dir, &["switch", "main"]);
    let repo = clone(&source, &["--single-branch"]);
    fetch_tag_alone(&repo, "v0.9.0");
    full_stops(&repo);
}

fn range_repo(nightly: bool, existing: &str) -> (TempDir, TempDir) {
    let source = origin("semver");
    git(source.path(), &["tag", "v1.3.0", "HEAD~3"]);
    if nightly {
        // Keep the parent of nightly outside the history of the version tags.
        commit(source.path(), "f", "fix: after nightly");
        git(source.path(), &["tag", "nightly", "HEAD^"]);
    }
    let repo = clone(&source, &["--depth", if nightly { "2" } else { "1" }]);
    git(
        repo.path(),
        &[
            "fetch", "--depth", "2", "origin", "tag", "v1.4.0", "tag", "v1.3.0",
        ],
    );
    std::fs::write(repo.path().join("CHANGELOG.md"), existing).unwrap();
    (source, repo)
}

#[test]
fn generated_section_needs_head() {
    let (_source, repo) = range_repo(false, GENERATED);
    run(repo.path(), WRITE)
        .code(1)
        .stderr(predicates::str::contains(
            "history of this branch is not complete",
        ));
    assert_eq!(
        std::fs::read_to_string(repo.path().join("CHANGELOG.md")).unwrap(),
        GENERATED
    );
}

fn writes(repo: &TempDir) {
    run(repo.path(), WRITE).success();
    assert!(
        std::fs::read_to_string(repo.path().join("CHANGELOG.md"))
            .unwrap()
            .contains("1.4.0")
    );
}

#[test]
fn plain_write_ignores_head() {
    writes(&range_repo(false, "# Changelog\n").1);
}

#[test]
fn nightly_covers_incremental_history() {
    let (_source, repo) = range_repo(true, GENERATED);
    run(repo.path(), &["changelog"])
        .code(1)
        .stdout("")
        .stderr(predicates::str::contains(
            "history of this branch is not complete",
        ));
    git(repo.path(), &["fetch", "--unshallow", "origin"]);
    run(repo.path(), &["changelog"]).success();
}

#[test]
fn nightly_covers_generated_section() {
    let (_source, repo) = range_repo(true, GENERATED);
    run(repo.path(), WRITE)
        .code(1)
        .stdout("")
        .stderr(predicates::str::contains(
            "history of this branch is not complete",
        ));
    assert_eq!(
        std::fs::read_to_string(repo.path().join("CHANGELOG.md")).unwrap(),
        GENERATED
    );
    git(repo.path(), &["fetch", "--unshallow", "origin"]);
    writes(&repo);
}
