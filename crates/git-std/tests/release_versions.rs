//! The versions of the workspace dependencies and of `project.toml` match the
//! git-std package version.
//!
//! The build does not find every difference: a dependency requirement of `0.1.0`
//! also accepts `0.1.1`, and nothing in the build reads `project.toml`.

use std::path::Path;

fn package_version() -> String {
    std::env::var("CARGO_PKG_VERSION").unwrap()
}

fn repository_toml(name: &str) -> toml::Table {
    // At run time, because checkouts can share a compiled test.
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let path = Path::new(&manifest_dir).join("../..").join(name);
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
    let crates: Vec<_> = dependencies
        .iter()
        .filter(|(_, dependency)| dependency.get("path").is_some())
        .collect();
    assert!(crates.len() >= 4, "library crates with a path: {crates:?}");
    for (name, dependency) in crates {
        assert_eq!(
            dependency
                .get("version")
                .and_then(|version| version.as_str()),
            Some(package_version().as_str()),
            "[workspace.dependencies] {name} in Cargo.toml"
        );
    }
}

#[test]
fn project_toml_version_matches_the_package_version() {
    assert_eq!(
        repository_toml("project.toml")["version"].as_str(),
        Some(package_version().as_str()),
        "version in project.toml"
    );
}
