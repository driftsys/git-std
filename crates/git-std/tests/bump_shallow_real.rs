pub mod shallow_support;
use shallow_support::*;
use tempfile::TempDir;

fn unchanged(source: TempDir, args: &[&str]) {
    let repo = clone(&source, &["--depth", "1", "--no-tags"]);
    let refs = git(repo.path(), &["show-ref", "--head"]);
    refused(&repo, args, "of this branch");
    assert_eq!(git(repo.path(), &["show-ref", "--head"]), refs);
    assert_eq!(git(repo.path(), &["status", "--porcelain"]), "");
}

#[test]
fn real_semver() {
    unchanged(origin("semver"), &["--yes"]);
}

#[test]
fn real_calver() {
    unchanged(origin("calver"), &["--yes"]);
}

#[test]
fn real_stable() {
    unchanged(origin("semver"), &["--yes", "--stable"]);
}

#[test]
fn real_monorepo() {
    unchanged(tagged_monorepo(), &["--yes"]);
}

#[test]
fn json_refusal_is_silent_on_stderr() {
    let repo = clone(&origin("semver"), &["--depth", "1"]);
    bump(&repo, &["--dry-run", "--format", "json"])
        .code(1)
        .stderr("");
}

fn custom(source: TempDir, version: &str) -> TempDir {
    let tag = format!("app-{version}");
    git(source.path(), &["tag", &tag, "HEAD~2"]);
    let repo = clone(&source, &["--depth", "1"]);
    fetch_tag_alone(&repo, &tag);
    let path = repo.path().join(".git-std.toml");
    let config = std::fs::read_to_string(&path).unwrap();
    std::fs::write(
        path,
        format!("{config}\n[versioning]\ntag_prefix = \"app-\"\n"),
    )
    .unwrap();
    repo
}

#[test]
fn custom_project_prefix() {
    refused(
        &custom(origin("semver"), "1.4.0"),
        &["--dry-run"],
        "since app-1.4.0",
    );
}

#[test]
fn custom_root_prefix() {
    refused(
        &custom(tagged_monorepo(), "1.4.0"),
        &["--dry-run"],
        "since app-1.4.0",
    );
}

#[test]
fn custom_calver_prefix() {
    let repo = custom(origin("calver"), "2026.12.3");
    run(repo.path(), &["version", "--next"])
        .code(1)
        .stderr(predicates::str::contains(
            "history since app-2026.12.3 is not complete",
        ));
}
