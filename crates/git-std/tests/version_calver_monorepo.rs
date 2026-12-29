//! Calver queries at and after a release.
mod version_plan;
use std::path::Path;
use version_plan::{PLAN, git, json, repository, stdout};

fn tag(dir: &Path, version: &str) {
    for prefix in ["v", "core@"] {
        git(dir, &["tag", &format!("{prefix}{version}")]);
    }
}

fn monorepo() -> tempfile::TempDir {
    let repo = repository("calver", true, None, "fix: one");
    tag(repo.path(), "2026.1.0");
    repo
}

#[test]
fn a_monorepo_without_a_commit_keeps_its_calver_version() {
    let repo = monorepo();
    let dir = repo.path();
    assert_eq!(json(dir, PLAN)["status"], "skipped");
    assert_eq!(stdout(dir, &["version", "--next"]), "2026.1.0\n");
    assert_eq!(stdout(dir, &["version", "--label"]), "none\n");
    let fields = json(dir, &["version", "--format", "json"]);
    assert_eq!(fields["next"], "2026.1.0");
    assert_eq!(fields["label"], "none");
    assert_eq!(fields["version"], "2026.1.0");
}

#[test]
fn a_tag_of_the_current_period_does_not_count_up() {
    let repo = repository("calver", true, None, "fix: one");
    let dir = repo.path();
    let plan = json(dir, PLAN);
    let version = plan["root_version"].as_str().unwrap();
    tag(dir, version);
    assert_eq!(stdout(dir, &["version", "--label"]), "none\n");
    assert_eq!(stdout(dir, &["version", "--next"]), format!("{version}\n"));
}

#[test]
fn a_monorepo_with_a_commit_gives_the_root_version_of_the_plan() {
    let repo = monorepo();
    let dir = repo.path();
    git(dir, &["commit", "--allow-empty", "-qm", "docs: two"]);
    let plan = json(dir, PLAN);
    assert_eq!(
        stdout(dir, &["version", "--next"]).trim_end(),
        plan["root_version"]
    );
    assert_eq!(stdout(dir, &["version", "--label"]), "calver\n");
}

#[test]
fn a_single_project_without_a_commit_still_gets_a_version() {
    let repo = repository("calver", false, None, "fix: one");
    let dir = repo.path();
    git(dir, &["tag", "v2026.1.0"]);
    let plan = json(dir, PLAN);
    assert_eq!(
        stdout(dir, &["version", "--next"]).trim_end(),
        plan["version"]
    );
    assert_eq!(stdout(dir, &["version", "--label"]), "calver\n");
}
