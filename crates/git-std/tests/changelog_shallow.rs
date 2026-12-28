pub mod shallow_support;
use shallow_support::*;
use tempfile::TempDir;

fn changelog(repo: &TempDir, args: &[&str]) -> assert_cmd::assert::Assert {
    assert_cmd::Command::new(assert_cmd::cargo::cargo_bin!("git-std"))
        .current_dir(repo.path())
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_STD_NO_UPDATE_CHECK", "1")
        .env("NO_COLOR", "1")
        .arg("changelog")
        .args(args)
        .assert()
}

fn stops(repo: &TempDir, args: &[&str], range: &str) {
    let expected = format!(
        "error: the history {range} is not complete\n  \
         hint: this clone is shallow, so tags and commits can be missing: \
         fetch them with git fetch --unshallow --tags\n"
    );
    changelog(repo, args).code(1).stdout("").stderr(expected);
}

fn matches_full(source: &TempDir, repo: &TempDir, args: &[&str]) {
    let full = changelog(source, args).success();
    let expected = full.get_output();
    changelog(repo, args)
        .success()
        .stdout(expected.stdout.clone())
        .stderr(expected.stderr.clone());
}

#[test]
fn an_incomplete_range_stops_the_changelog() {
    let source = origin("semver");
    let cut = clone(&source, &["--depth", "1"]);
    fetch_tag_alone(&cut, "v1.4.0");
    for repo in [
        clone(&source, &["--depth", "1", "--no-tags"]),
        clone(&source, &["--depth", "4", "--no-tags"]),
        cut,
    ] {
        stops(&repo, &[], "of this branch");
        stops(&repo, &["--write"], "of this branch");
        assert!(!repo.path().join("CHANGELOG.md").exists());
    }
}

#[test]
fn a_refused_write_preserves_the_file() {
    let repo = clone(&origin("semver"), &["--depth", "4", "--no-tags"]);
    let path = repo.path().join("CHANGELOG.md");
    let original = "# Changelog\n\n## Previous\n";
    std::fs::write(&path, original).unwrap();
    let result = changelog(&repo, &["--write"]);
    assert_eq!(std::fs::read_to_string(path).unwrap(), original);
    result.code(1).stdout("");
}

#[test]
fn a_complete_range_prints_the_unreleased_section() {
    let source = origin("semver");
    let release = tagged("semver");
    for (full, depth) in [(&source, "4"), (&source, "3"), (&release, "1")] {
        matches_full(full, &clone(full, &["--depth", depth]), &[]);
    }
}

#[test]
fn the_full_changelog_needs_the_whole_history() {
    let source = origin("semver");
    for depth in ["4", "3"] {
        stops(
            &clone(&source, &["--depth", depth]),
            &["--full"],
            "of this branch",
        );
    }
}

#[test]
fn a_package_uses_its_own_tag() {
    let source = tagged_monorepo();
    let args = ["--package", "core"];
    let repo = clone(&source, &["--depth", "3"]);
    fetch_tag_alone(&repo, "core@1.0.0");
    stops(&repo, &args, "since core@1.0.0");
    matches_full(&source, &repo, &[]);
    matches_full(&source, &clone(&source, &["--depth", "5"]), &args);
    let missing = clone(&source, &["--depth", "3"]);
    stops(&missing, &args, "of this branch");
}

#[test]
fn an_explicit_range_checks_its_own_endpoints() {
    let source = origin("semver");
    let repo = clone(&source, &["--depth", "1"]);
    fetch_tag_alone(&repo, "v1.4.0");
    stops(&repo, &["--range", "v1.4.0..HEAD"], "since v1.4.0");
    let recent = clone(&source, &["--depth", "2"]);
    matches_full(&source, &recent, &["--range", "HEAD~1..HEAD"]);
    stops(&repo, &["--range", "HEAD..v1.4.0"], "of this branch");
}

#[test]
fn a_range_write_checks_the_unreleased_section_it_rebuilds() {
    let repo = clone(&origin("semver"), &["--depth", "3", "--no-tags"]);
    let path = repo.path().join("CHANGELOG.md");
    let original = "# Changelog\n\n## Unreleased (2026-12-28)\n\n- Keep this\n";
    std::fs::write(&path, original).unwrap();
    stops(
        &repo,
        &["--range", "HEAD~2..HEAD~1", "--write"],
        "of this branch",
    );
    assert_eq!(std::fs::read_to_string(path).unwrap(), original);
}
