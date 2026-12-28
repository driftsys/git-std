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
    assert_eq!(
        plan(&clone(&merged(), &["--depth", "3"]))["version"],
        "1.5.0"
    );
}

#[test]
fn a_cut_merged_branch_stops_the_bump() {
    let source = merged();
    let repo = clone(&source, &["--depth", "2"]);
    fetch_tag_alone(&repo, "v1.4.0");
    refused(&repo, &["--dry-run"], "since v1.4.0");
}
