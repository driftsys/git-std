pub mod shallow_support;
use shallow_support::*;
use tempfile::TempDir;

#[test]
fn a_shallow_clone_without_tags_stops_the_bump() {
    for scheme in ["semver", "patch", "calver"] {
        let source = origin(scheme);
        let repo = clone(&source, &["--depth", "1", "--no-tags"]);
        refused(&repo, &["--dry-run"], "of this branch");
        let result = bump(&repo, &["--dry-run", "--format", "json"]).code(1);
        let document: serde_json::Value =
            serde_json::from_slice(&result.get_output().stdout).unwrap();
        assert_eq!(document["exit_code"], 1);
        assert_eq!(
            document["diagnostics"][0]["code"],
            "GITSTD-HISTORY-INCOMPLETE"
        );
    }
}

#[test]
fn a_refused_bump_changes_nothing() {
    let repo = clone(&origin("patch"), &["--depth", "1", "--no-tags"]);
    let head = git(repo.path(), &["rev-parse", "HEAD"]);
    refused(&repo, &["--yes"], "of this branch");
    assert_eq!(git(repo.path(), &["tag"]), "");
    assert_eq!(git(repo.path(), &["rev-parse", "HEAD"]), head);
    assert_eq!(git(repo.path(), &["status", "--porcelain"]), "");
}

#[test]
fn missing_commits_since_the_tag_stop_the_bump() {
    for scheme in ["semver", "patch", "calver"] {
        let source = origin(scheme);
        let repo = clone(&source, &["--depth", "1"]);
        let tag = if scheme == "calver" {
            "v2026.12.3"
        } else {
            "v1.4.0"
        };
        fetch_tag_alone(&repo, tag);
        refused(&repo, &["--dry-run"], &format!("since {tag}"));
    }
}

#[test]
fn commits_without_their_tag_stop_the_bump() {
    let repo = clone(&origin("patch"), &["--depth", "4", "--no-tags"]);
    refused(&repo, &["--dry-run"], "of this branch");
}

#[test]
fn stable_and_overrides_need_complete_history() {
    let repo = clone(&origin("semver"), &["--depth", "1", "--no-tags"]);
    for args in [
        &["--stable"][..],
        &["--skip-changelog"],
        &["--release-as", "patch"],
        &["--first-release"],
        &["--force"],
    ] {
        refused(&repo, &[&["--dry-run"], args].concat(), "of this branch");
    }
}

#[test]
fn a_complete_range_plans_as_the_full_repository() {
    for scheme in ["semver", "calver"] {
        let source = origin(scheme);
        let expected = plan(&source);
        assert!(expected["version"].is_string());
        for depth in ["4", "3"] {
            assert_eq!(
                plan(&clone(&source, &["--depth", depth]))["version"],
                expected["version"]
            );
        }
    }
    assert_eq!(
        plan(&clone(&tagged("semver"), &["--depth", "1"]))["status"],
        "skipped"
    );
}

fn merged() -> TempDir {
    let repo = tagged("semver");
    let dir = repo.path();
    git(dir, &["switch", "-c", "side"]);
    commit(dir, "s", "feat: side1");
    commit(dir, "s", "chore: side2");
    git(dir, &["switch", "main"]);
    commit(dir, "f", "fix: a");
    git(dir, &["merge", "--no-ff", "side", "-m", "Merge side"]);
    repo
}

#[test]
fn a_branch_that_starts_at_the_tag_is_complete() {
    let source = merged();
    let repo = clone(&source, &["--depth", "3"]);
    assert_eq!(plan(&repo)["version"], "1.5.0");
    compare(
        &clone(&source, &[]),
        &repo,
        &["bump", "--dry-run", "--format", "json"],
    );
}

#[test]
fn a_cut_merged_branch_stops_the_bump() {
    let source = merged();
    let repo = clone(&source, &["--depth", "2"]);
    fetch_tag_alone(&repo, "v1.4.0");
    refused(&repo, &["--dry-run"], "since v1.4.0");
}

#[test]
fn a_boundary_merge_needs_its_second_parent() {
    let source = tagged("semver");
    let dir = source.path();
    git(dir, &["switch", "-c", "side"]);
    commit(dir, "s", "feat: side");
    git(dir, &["switch", "main"]);
    git(dir, &["merge", "--no-ff", "side", "-m", "Merge side"]);
    let repo = clone(&source, &["--depth", "1"]);
    fetch_tag_alone(&repo, "v1.4.0");
    refused(&repo, &["--dry-run"], "since v1.4.0");
}

#[test]
fn a_separately_fetched_parent_outside_the_tag_stops_the_bump() {
    let source = origin("semver");
    let parent = git(source.path(), &["rev-parse", "HEAD^"]);
    let repo = clone(&source, &["--depth", "1"]);
    fetch_tag_alone(&repo, "v1.4.0");
    git(repo.path(), &["fetch", "--depth", "1", "origin", &parent]);
    git(repo.path(), &["cat-file", "-e", &parent]);
    refused(&repo, &["--dry-run"], "since v1.4.0");
}

#[test]
fn a_branch_from_before_the_tag_needs_the_tags_parent() {
    let source = tagged("semver");
    let dir = source.path();
    git(dir, &["switch", "-c", "side", "HEAD^"]);
    commit(dir, "s", "feat: side1");
    commit(dir, "s", "chore: side2");
    git(dir, &["switch", "main"]);
    commit(dir, "f", "fix: main");
    git(dir, &["merge", "--no-ff", "side", "-m", "Merge side"]);
    let shallow = clone(&source, &["--depth", "3"]);
    refused(&shallow, &["--dry-run"], "since v1.4.0");
    let deeper = clone(&source, &["--depth", "4"]);
    let full = plan(&source);
    assert_eq!(full["version"], "1.5.0");
    assert_eq!(plan(&deeper)["version"], full["version"]);
}

#[test]
fn json_names_the_incomplete_range() {
    let source = origin("semver");
    let repo = clone(&source, &["--depth", "1"]);
    fetch_tag_alone(&repo, "v1.4.0");
    let result = bump(&repo, &["--dry-run", "--format", "json"]).code(1);
    let document: serde_json::Value = serde_json::from_slice(&result.get_output().stdout).unwrap();
    assert_eq!(
        document["diagnostics"][0]["message"],
        "the history since v1.4.0 is not complete"
    );
}

#[test]
fn a_refused_tagged_bump_preserves_refs_and_files() {
    let source = origin("patch");
    let repo = clone(&source, &["--depth", "1"]);
    fetch_tag_alone(&repo, "v1.4.0");
    let dir = repo.path();
    let refs = git(dir, &["show-ref", "--head"]);
    refused(&repo, &["--yes"], "since v1.4.0");
    assert_eq!(git(dir, &["show-ref", "--head"]), refs);
    assert_eq!(git(dir, &["status", "--porcelain"]), "");
}

#[test]
fn stable_refuses_a_cut_tagged_range() {
    let source = origin("semver");
    let repo = clone(&source, &["--depth", "1"]);
    fetch_tag_alone(&repo, "v1.4.0");
    refused(&repo, &["--dry-run", "--stable"], "since v1.4.0");
}

#[test]
fn a_long_branch_from_before_the_tag_matches_the_full_plan() {
    let source = init();
    let dir = source.path();
    commit(dir, "f", "feat: base");
    git(dir, &["switch", "-c", "side"]);
    for i in 1..=3 {
        commit(dir, "s", &format!("fix: side {i}"));
    }
    git(dir, &["switch", "main"]);
    commit(dir, "f", "fix: release");
    git(dir, &["tag", "v1.0.0"]);
    commit(dir, "f", "chore: main");
    git(dir, &["merge", "--no-ff", "side", "-m", "chore: merge"]);
    let repo = clone(&source, &["--depth", "4"]);
    assert_eq!(git(repo.path(), &["rev-list", "--count", "HEAD"]), "7");
    compare(
        &clone(&source, &[]),
        &repo,
        &["bump", "--dry-run", "--format", "json"],
    );
}

#[test]
fn a_fetched_tag_adjacent_to_head_is_disconnected() {
    let source = tagged("semver");
    commit(source.path(), "f", "fix: child");
    let repo = clone(&source, &["--depth", "1"]);
    fetch_tag_alone(&repo, "v1.4.0");
    refused(&repo, &["--dry-run"], "since v1.4.0");
}
