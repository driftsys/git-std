mod renamed_package_support;
mod version_file_support;

use std::path::Path;

use renamed_package_support::*;
use version_file_support::{git, repository, std_command};

fn move_package(path: &Path, from: &str, to: &str) {
    std::fs::create_dir(path.join("libs")).unwrap();
    git(path, &["mv", from, to]);
    git(path, &["commit", "--quiet", "-m", "refactor: move package"]);
}

#[test]
fn moved_owner_suppresses_command() {
    let repo = two_directories(("@s/web", "1.4.2"), "1.4.2", &["web@1.4.2", "@s/web@1.4.2"]);
    let path = repo.path();
    move_package(path, "packages/web", "libs/frontend");
    commit(path, "apps/web/new", "fix: change");
    assert_stops(path, "'@s/site' (tag 'web@1.4.2')", &[]);
    let output = std_command(path, &["bump", "--dry-run", "--format", "json"]);
    let document: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(document["diagnostics"][0]["code"], "GITSTD-BUMP-PLAN");
}

#[test]
fn moved_owner_does_not_stop_released_package() {
    let repo = two_directories(
        ("@s/web", "1.4.2"),
        "1.4.2",
        &["web@1.4.2", "@s/web@1.4.2", "@s/site@1.0.0"],
    );
    let path = repo.path();
    move_package(path, "packages/web", "libs/frontend");
    commit(path, "apps/web/new", "fix: change");
    assert_eq!(planned(path), ["@s/site 1.0.1 (1)"]);
}

#[test]
fn current_owner_keeps_existing_behavior() {
    for own in [false, true] {
        let mut tags = vec!["web@1.4.2", "@s/web@1.4.2"];
        if own {
            tags.push("@s/site@1.0.0");
        }
        let repo = two_directories(("@s/web", "1.4.2"), "1.4.2", &tags);
        let path = repo.path();
        commit(path, "apps/web/new", "fix: change");
        if own {
            assert_eq!(planned(path), ["@s/site 1.0.1 (1)"]);
        } else {
            assert_stops(path, "'@s/site' (tag 'web@1.4.2')", &[]);
        }
    }
}

#[test]
fn moved_unrelated_package_with_same_version_keeps_command() {
    let files = [
        ("packages/web/package.json", &*manifest("@s/web", "1.4.2")),
        ("packages/api/package.json", &*manifest("@s/api", "1.4.2")),
        // This directory was not the one of the package `@s/api`.
        ("tests/web/package.json", &*manifest("example", "1.0.0")),
        // Only a version file identifies the package of a directory.
        ("tests/web/README.md", "@s/api"),
    ];
    let repo = npm(MONOREPO, TWO_LISTS, &files, &["web@1.4.2", "@s/api@1.4.2"]);
    let path = repo.path();
    move_package(path, "packages/api", "libs/backend");
    commit(path, "packages/web/new", "fix: change");
    assert_stops(
        path,
        "'@s/web' (tag 'web@1.4.2')",
        &[("@s/web@1.4.2", "web@1.4.2")],
    );
}

#[test]
fn own_directory_with_dots_is_not_another_directory() {
    for directory in ["./packages/web", "./packages/../packages/web"] {
        let list = format!(r#"{{"workspace":["{directory}","./libs/backend"]}}"#);
        // The name of the other package is also in this file.
        let web = r#"{"name":"@s/web","version":"1.4.2","imports":{"api":"@s/api"}}"#;
        let repo = repository(&[
            (".git-std.toml", MONOREPO),
            ("deno.json", &list),
            ("packages/web/deno.json", web),
            ("packages/api/deno.json", &manifest("@s/api", "1.4.2")),
        ]);
        let path = repo.path();
        git(path, &["tag", "web@1.4.2", "v1.0.0"]);
        git(path, &["tag", "@s/api@1.4.2", "v1.0.0"]);
        move_package(path, "packages/api", "libs/backend");
        assert_stops(
            path,
            "'@s/web' (tag 'web@1.4.2')",
            &[("@s/web@1.4.2", "web@1.4.2")],
        );
    }
}

#[test]
fn moved_package_without_matching_tag_keeps_command() {
    let tags = ["web@1.4.2", "@s/web@1.4.1"];
    let repo = two_directories(("@s/web", "1.4.2"), "1.4.2", &tags);
    let path = repo.path();
    move_package(path, "packages/web", "libs/frontend");
    commit(path, "apps/web/new", "fix: change");
    assert_stops(
        path,
        "'@s/site' (tag 'web@1.4.2')",
        &[("@s/site@1.4.2", "web@1.4.2")],
    );
}

#[test]
fn unmoved_unrelated_package_with_matching_tag_keeps_command() {
    let repo = workspace(MONOREPO, LIST, &[]);
    let path = repo.path();
    let example = r#"{"name":"example","dependencies":{"@s/api":"1.4.2"}}"#;
    std::fs::create_dir_all(path.join("apps/web")).unwrap();
    std::fs::write(path.join("apps/web/package.json"), example).unwrap();
    git(path, &["add", "apps"]);
    git(path, &["commit", "-m", "chore: add another directory"]);
    git(path, &["tag", "web@1.4.2"]);
    git(path, &["tag", "@s/api@1.4.2"]);
    assert_stops(
        path,
        "'@s/web' (tag 'web@1.4.2')",
        &[("@s/web@1.4.2", "web@1.4.2")],
    );
}
