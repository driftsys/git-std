//! The directories that the search for an entry of an npm workspace with a wildcard gives.

mod version_file_support;

use std::path::Path;
use version_file_support::*;

const MONOREPO: (&str, &str) = (".git-std.toml", "monorepo = true\n");

fn manifest(name: &str) -> String {
    format!("{{\"name\": \"{name}\", \"version\": \"1.0.0\"}}")
}

fn root(entries: &str) -> String {
    format!("{{\"workspaces\": {entries}}}")
}

/// Whether `git std lint --strict` accepts a commit with `scope`.
fn is_scope(repo: &Path, scope: &str) -> bool {
    let message = format!("fix({scope}): x");
    let output = std_command(repo, &["lint", "--strict", &message]);
    assert!(matches!(output.status.code(), Some(0 | 1)), "{output:?}");
    output.status.success()
}

/// Each package that a bump would release, as `<name> <path>`.
fn planned(repo: &Path) -> Vec<String> {
    let output = succeeds(repo, &["bump", "--dry-run", "--format", "json"]);
    let plan: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let packages = plan["packages"].as_array().unwrap().iter();
    let line = |package: &serde_json::Value| {
        let name = package["name"].as_str().unwrap();
        format!("{name} {}", package["path"].as_str().unwrap())
    };
    packages.map(line).collect()
}

/// The search goes through `packages` and `packages/a`, but the entry matches neither.
#[test]
fn a_directory_on_the_way_to_a_match_is_not_matched() {
    let repo = repository_without_tag_of_a(&[
        MONOREPO,
        ("package.json", &root(r#"["packages/*/*"]"#)),
        ("packages/a/package.json", &manifest("a")),
    ]);
    // The list matches no package, so the search for version files decides.
    assert_eq!(planned(repo.path()), ["a packages/a"]);

    let repo = repository_without_tag_of_a(&[
        MONOREPO,
        ("package.json", &root(r#"["packages/*"]"#)),
        ("packages/package.json", &manifest("parent")),
        ("packages/a/package.json", &manifest("a")),
    ]);
    assert_eq!(planned(repo.path()), ["a packages/a"]);
    assert!(!is_scope(repo.path(), "parent"));
}

/// A hidden directory that `**` finds is no member, but its name is a commit scope.
#[test]
fn the_search_enters_hidden_directories() {
    let repo = repository_without_tag_of_a(&[
        MONOREPO,
        ("package.json", &root(r#"["packages/**"]"#)),
        ("packages/a/package.json", &manifest("a")),
        ("packages/.old/package.json", &manifest("old-one")),
        ("packages/.old/deep/package.json", &manifest("old-two")),
    ]);
    assert_eq!(planned(repo.path()), ["a packages/a"]);
    assert!(is_scope(repo.path(), "old-one"));
    assert!(is_scope(repo.path(), "old-two"));
    assert!(!is_scope(repo.path(), "other"));
}
