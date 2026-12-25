//! The versions written in the repository match the git-std package version.
//!
//! A release that leaves one of them at the old version still builds, because
//! `0.1.0` as a dependency requirement also accepts `0.1.1`.

use std::path::Path;

const PACKAGE_VERSION: &str = env!("CARGO_PKG_VERSION");

fn repository_toml(name: &str) -> toml::Table {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(name);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()))
        .parse()
        .unwrap_or_else(|error| panic!("cannot parse {}: {error}", path.display()))
}

#[test]
fn workspace_dependency_versions_match_the_package_version() {
    let manifest = repository_toml("Cargo.toml");
    let dependencies = manifest["workspace"]["dependencies"]
        .as_table()
        .expect("[workspace.dependencies]");
    let members: Vec<_> = dependencies
        .iter()
        .filter(|(_, dependency)| dependency.get("path").is_some())
        .collect();

    assert!(!members.is_empty(), "no workspace path dependencies found");
    for (name, dependency) in members {
        assert_eq!(
            dependency
                .get("version")
                .and_then(|version| version.as_str()),
            Some(PACKAGE_VERSION),
            "[workspace.dependencies] {name} in Cargo.toml"
        );
    }
}

#[test]
fn project_toml_version_matches_the_package_version() {
    assert_eq!(
        repository_toml("project.toml")["version"].as_str(),
        Some(PACKAGE_VERSION),
        "version in project.toml"
    );
}
