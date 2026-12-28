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
    stops(&repo, &[], "of this branch");
    matches_full(&source, &clone(&source, &["--depth", "5"]), &args);
    let missing = clone(&source, &["--depth", "3"]);
    stops(&missing, &args, "of this branch");
    matches_full(&source, &missing, &[]);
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

fn with_side_branch() -> TempDir {
    let source = origin("semver");
    let dir = source.path();
    git(dir, &["switch", "-c", "side", "HEAD~3"]);
    commit(dir, "side", "feat: earlier change");
    commit(dir, "side", "fix: later change");
    git(dir, &["switch", "main"]);
    source
}

#[test]
fn full_needs_the_history_of_a_tag_outside_head() {
    let source = with_side_branch();
    git(source.path(), &["tag", "v0.9.0", "side"]);
    changelog(&source, &["--full"])
        .success()
        .stdout(predicates::str::contains("earlier change"));
    let repo = clone(&source, &["--single-branch"]);
    fetch_tag_alone(&repo, "v0.9.0");
    stops(&repo, &["--full"], "of this branch");
    let path = repo.path().join("CHANGELOG.md");
    std::fs::write(&path, "original").unwrap();
    stops(&repo, &["--full", "--write"], "of this branch");
    assert_eq!(std::fs::read_to_string(path).unwrap(), "original");
}

#[test]
fn full_ignores_a_boundary_on_an_untagged_branch() {
    let source = with_side_branch();
    let repo = clone(&source, &["--single-branch"]);
    git(
        repo.path(),
        &["fetch", "--depth", "1", "origin", "side:side"],
    );
    assert_eq!(
        git(repo.path(), &["rev-parse", "--is-shallow-repository"]),
        "true"
    );
    matches_full(&clone(&source, &[]), &repo, &["--full"]);
}

#[test]
fn full_preserves_all_monorepo_files_on_refusal() {
    let repo = clone(&tagged_monorepo(), &["--depth", "3"]);
    let paths = ["CHANGELOG.md", "core/CHANGELOG.md"].map(|name| repo.path().join(name));
    for path in &paths {
        std::fs::write(path, "original").unwrap();
    }
    let result = changelog(&repo, &["--full", "--write"]);
    for path in paths {
        assert_eq!(std::fs::read_to_string(path).unwrap(), "original");
    }
    result.code(1).stdout("");
}

#[test]
fn a_refused_range_names_the_custom_tag() {
    let source = origin("semver");
    git(source.path(), &["tag", "app-1.4.0", "HEAD~2"]);
    let repo = clone(&source, &["--depth", "1"]);
    std::fs::write(
        repo.path().join(".git-std.toml"),
        "[versioning]\ntag_prefix = \"app-\"\n",
    )
    .unwrap();
    fetch_tag_alone(&repo, "app-1.4.0");
    stops(&repo, &["--range", "app-1.4.0..HEAD"], "since app-1.4.0");
}

#[test]
fn an_incomplete_calver_range_is_refused() {
    let source = origin("calver");
    let repo = clone(&source, &["--depth", "1"]);
    fetch_tag_alone(&repo, "v2026.12.3");
    stops(&repo, &["--range", "v2026.12.3..HEAD"], "since v2026.12.3");
}
