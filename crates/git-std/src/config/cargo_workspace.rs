//! The members of a Cargo workspace, and the crates that it excludes.

use std::path::{Component, Path, PathBuf};

use super::PackageConfig;
use super::manifest::ManifestReader;
use super::workspace::expand_glob;

/// Whether the `[workspace]` table of the manifest in `root` excludes the crate in `dir`.
///
/// As in Cargo, `exclude` has paths and not patterns, and a path includes the
/// directories below it. A crate that `members` names without a pattern is a member.
pub fn is_excluded(root: &Path, workspace: &toml::Value, dir: &Path) -> bool {
    let absolute = |path: &Path| std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let root = without_dots(&absolute(root));
    // An entry can also name the manifest.
    let manifest = without_dots(&absolute(dir)).join("Cargo.toml");
    let has_path = |field| {
        let paths = workspace.get(field).and_then(toml::Value::as_array);
        let mut paths = paths.into_iter().flatten().filter_map(toml::Value::as_str);
        // Cargo does not resolve `..` here.
        paths.any(|path| manifest.starts_with(root.join(path)))
    };
    has_path("exclude") && !has_path("members")
}

/// The crates that `members` in the `Cargo.toml` of `root` matches, without those that the
/// workspace excludes, or only those.
pub(super) fn members(
    root: &Path,
    excluded: bool,
    manifests: &mut ManifestReader,
) -> Option<Vec<PackageConfig>> {
    let table = manifests.toml(&root.join("Cargo.toml"))?;
    let workspace = table.get("workspace")?;

    let mut packages = Vec::new();
    for member in workspace.get("members")?.as_array()? {
        for path in expand_glob(root, member.as_str()?) {
            let dir = root.join(&path);
            if is_excluded(root, workspace, &dir) != excluded {
                continue;
            }
            if let Some(name) = read_package_name(&dir.join("Cargo.toml")) {
                packages.push(PackageConfig {
                    name,
                    path,
                    ..Default::default()
                });
            }
        }
    }
    Some(packages)
}

/// Read `[package] name` from the `Cargo.toml` of a crate.
fn read_package_name(path: &Path) -> Option<String> {
    let content = std::fs::read_to_string(path).ok()?;
    let table: toml::Table = content.parse().ok()?;
    let package = table.get("package")?.as_table()?;
    package.get("name")?.as_str().map(String::from)
}

/// Remove the crates that the workspace in `root` excludes. Other packages stay.
pub(super) fn remove_excluded_crates(root: &Path, packages: &mut Vec<PackageConfig>) {
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).unwrap_or_default();
    let manifest: toml::Table = manifest.parse().unwrap_or_default();
    let Some(workspace) = manifest.get("workspace") else {
        return;
    };
    packages.retain(|package| {
        let dir = root.join(&package.path);
        !dir.join("Cargo.toml").exists() || !is_excluded(root, workspace, &dir)
    });
}

/// `path` without `.` and `..` components.
pub(super) fn without_dots(path: &Path) -> PathBuf {
    let mut result = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                result.pop();
            }
            part => result.push(part),
        }
    }
    result
}
