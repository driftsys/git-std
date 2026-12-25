//! The versions of the workspace dependencies and of `project.toml` match the
//! git-std package version.
//!
//! The build does not find every difference: a dependency requirement of `0.1.0`
//! also accepts `0.1.1`, and nothing in the build reads `project.toml`.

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
    for name in [
        "standard-commit",
        "standard-version",
        "standard-changelog",
        "standard-githooks",
    ] {
        let dependency = &dependencies[name];
        assert!(dependency.get("path").is_some(), "{name} has no path");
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
