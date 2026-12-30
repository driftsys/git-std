//! Workspace auto-discovery for monorepo package detection.
//!
//! Scans workspace manifests to discover packages when `monorepo = true`
//! and no explicit `[[packages]]` are configured. Priority:
//! 1. Cargo (`[workspace] members` in `Cargo.toml`)
//! 2. npm/yarn/pnpm (`"workspaces"` in `package.json`)
//! 3. Deno (`"workspace"` in `deno.json` / `deno.jsonc`)
//! 4. Plain scan (any subdirectory containing a version file)

use std::path::{Component, Path, PathBuf};

use super::PackageConfig;
use super::cargo_workspace::{self, remove_excluded_crates, without_dots};
use super::deno_workspace;
use super::manifest::{InvalidManifest, ManifestReader};
use super::npm_workspace;

/// Discover packages from workspace manifests.
///
/// A workspace can list its own root as a member. This member is not a package
/// here, because its version is the one of the root.
pub fn discover_packages(root: &Path) -> Vec<PackageConfig> {
    let mut packages = discover_members(root, &mut ManifestReader::default());
    // Two patterns can match one directory, or two entries can spell it
    // with different letter case.
    let mut seen = std::collections::HashSet::new();
    packages
        .retain(|package| !is_root(package) && seen.insert(without_dots(Path::new(&package.path))));
    super::letter_case::merge_spellings(root, &mut packages);
    packages
}

/// The package in the root, if the workspace lists it as a member.
pub fn discover_root_member(root: &Path) -> Option<PackageConfig> {
    let packages = discover_members(root, &mut ManifestReader::default());
    packages.into_iter().find(is_root)
}

/// The first manifest that is not valid and from which the discovery needs the members or
/// a name. Without it, the packages can have other names, or be other ones.
pub fn invalid_manifest(root: &Path) -> Option<InvalidManifest> {
    let mut manifests = ManifestReader::default();
    discover_members(root, &mut manifests);
    manifests.invalid
}

/// The packages that a pattern of the Cargo workspace, or else of the npm workspace,
/// matches, but that are not members. For npm, a package below `node_modules` is not one
/// of them.
pub fn discover_excluded_packages(root: &Path) -> Vec<PackageConfig> {
    let manifests = &mut ManifestReader::default();
    let mut excluded = cargo_workspace::members(root, true, manifests).unwrap_or_default();
    let members = cargo_workspace::members(root, false, manifests).unwrap_or_default();
    if members.is_empty() {
        excluded.extend(npm_workspace::ignored(root));
    }
    excluded
}

/// Whether the path is empty or has only `.` components.
fn is_root(package: &PackageConfig) -> bool {
    Path::new(&package.path)
        .components()
        .all(|part| part == Component::CurDir)
}

/// Tries each ecosystem in priority order. Falls back to scanning subdirectories for
/// version files, except if Deno has a `workspace` list with entries, or if the npm list
/// gives no member and either matches packages that it ignores (an exclusion, the rule for
/// hidden names or the rule for links removes them), has an entry with the name
/// `node_modules`, or has an entry whose search stopped at a link before its last name.
fn discover_members(root: &Path, manifests: &mut ManifestReader) -> Vec<PackageConfig> {
    cargo_or_node(root, manifests)
        .or_else(|| deno_workspace::members(root, manifests))
        .or_else(|| is_all_ignored(root).then(Vec::new))
        .unwrap_or_else(|| discover_plain(root))
}

/// Whether the npm `workspaces` list matches packages that it ignores, has an entry with
/// the name `node_modules`, or has an entry whose search stopped at a link. The list gives
/// no other package if this decides.
fn is_all_ignored(root: &Path) -> bool {
    npm_workspace::has_unused_entry(root)
}

/// The members of the Cargo workspace, or else of the npm workspace. `None` if neither
/// has a member.
fn cargo_or_node(root: &Path, manifests: &mut ManifestReader) -> Option<Vec<PackageConfig>> {
    cargo_workspace::members(root, false, manifests)
        .filter(|members| !members.is_empty())
        .or_else(|| npm_workspace::members(root, manifests).filter(|m| !m.is_empty()))
}

/// The name of the npm or Deno manifest in `root`, if its list has entries and decides the
/// packages, but gives none.
pub fn list_without_package(root: &Path) -> Option<&'static str> {
    let manifests = &mut ManifestReader::default();
    if cargo_or_node(root, manifests).is_some() {
        return None;
    }
    let deno = deno_workspace::members(root, manifests);
    if deno.iter().flatten().any(|package| !is_root(package)) {
        None
    } else if is_all_ignored(root) {
        Some("package.json")
    } else {
        deno.and_then(|_| deno_workspace::root_manifest(root))
    }
}

/// Version files that indicate a package directory.
const VERSION_FILE_NAMES: &[&str] = &[
    "Cargo.toml",
    "package.json",
    "deno.json",
    "deno.jsonc",
    "pyproject.toml",
    "pubspec.yaml",
    "VERSION",
];

/// Discover packages by scanning subdirectories for version files.
fn discover_plain(root: &Path) -> Vec<PackageConfig> {
    let mut packages = scan_directories(root);
    remove_excluded_crates(root, &mut packages);
    npm_workspace::remove_excluded(root, &mut packages);
    packages.sort_by(|a, b| a.name.cmp(&b.name));
    packages
}

/// Directory names from the version-file scan, including excluded packages.
pub fn scanned_directory_names(root: &Path) -> Vec<String> {
    scan_directories(root)
        .into_iter()
        .map(|package| package.name)
        .collect()
}

/// Scan direct subdirectories of `crates/`, `packages/`, `modules/` and
/// `libs/`.
fn scan_directories(root: &Path) -> Vec<PackageConfig> {
    let mut packages = Vec::new();
    let mut seen = std::collections::HashSet::new();

    // Scan known workspace directories first
    let workspace_dirs = ["crates", "packages", "modules", "libs"];
    for dir in &workspace_dirs {
        let parent = root.join(dir);
        if parent.is_dir() {
            scan_subdirs(root, &parent, &mut packages, &mut seen);
        }
    }

    packages
}

/// Scan subdirectories for version files and add them as packages.
fn scan_subdirs(
    root: &Path,
    parent: &Path,
    packages: &mut Vec<PackageConfig>,
    seen: &mut std::collections::HashSet<String>,
) {
    let Ok(entries) = std::fs::read_dir(parent) else {
        return;
    };
    for entry in entries.flatten() {
        let entry_path = entry.path();
        if !entry_path.is_dir() {
            continue;
        }
        let has_version_file = VERSION_FILE_NAMES
            .iter()
            .any(|f| entry_path.join(f).exists());
        if !has_version_file {
            continue;
        }
        let rel_path = entry_path
            .strip_prefix(root)
            .unwrap_or(&entry_path)
            .to_string_lossy()
            .to_string();
        if !seen.insert(rel_path.clone()) {
            continue;
        }
        let name = entry.file_name().to_str().unwrap_or_default().to_string();
        packages.push(PackageConfig {
            name,
            path: rel_path,
            ..Default::default()
        });
    }
}

/// Expand a glob pattern relative to root, returning matching directory paths
/// as strings relative to root.
pub(super) fn expand_glob(root: &Path, pattern: &str) -> Vec<String> {
    // A `[` in the path of the repository is not a part of the pattern.
    let escaped = PathBuf::from(glob::Pattern::escape(&root.to_string_lossy()));
    let full_pattern = escaped.join(pattern);
    let pattern_str = full_pattern.to_string_lossy();

    let mut results = Vec::new();
    if let Ok(entries) = glob::glob(&pattern_str) {
        for entry in entries.flatten() {
            if entry.is_dir()
                && let Ok(rel) = entry.strip_prefix(root)
            {
                results.push(rel.to_string_lossy().to_string());
            }
        }
    }
    results.sort();
    results
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_file(root: &Path, path: &str, content: &str) {
        let full = root.join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, content).unwrap();
    }

    // ── Cargo workspace ─────────────────────────────────────

    #[test]
    fn cargo_workspace_discovered() {
        let dir = tempfile::tempdir().unwrap();
        write_file(
            dir.path(),
            "Cargo.toml",
            r#"
[workspace]
members = ["crates/core", "crates/cli"]
"#,
        );
        write_file(
            dir.path(),
            "crates/core/Cargo.toml",
            r#"
[package]
name = "my-core"
version = "0.1.0"
"#,
        );
        write_file(
            dir.path(),
            "crates/cli/Cargo.toml",
            r#"
[package]
name = "my-cli"
version = "0.1.0"
"#,
        );

        let packages = discover_packages(dir.path());
        assert_eq!(packages.len(), 2);
        assert_eq!(packages[0].name, "my-core");
        assert_eq!(packages[0].path, "crates/core");
        assert_eq!(packages[1].name, "my-cli");
        assert_eq!(packages[1].path, "crates/cli");
    }

    #[test]
    fn cargo_workspace_with_glob() {
        let dir = tempfile::tempdir().unwrap();
        write_file(
            dir.path(),
            "Cargo.toml",
            r#"
[workspace]
members = ["crates/*"]
"#,
        );
        write_file(
            dir.path(),
            "crates/alpha/Cargo.toml",
            r#"
[package]
name = "alpha"
version = "0.1.0"
"#,
        );
        write_file(
            dir.path(),
            "crates/beta/Cargo.toml",
            r#"
[package]
name = "beta"
version = "0.1.0"
"#,
        );

        let packages = discover_packages(dir.path());
        assert_eq!(packages.len(), 2);
        assert_eq!(packages[0].name, "alpha");
        assert_eq!(packages[1].name, "beta");
    }

    // ── npm workspace ───────────────────────────────────────

    #[test]
    fn npm_workspace_discovered() {
        let dir = tempfile::tempdir().unwrap();
        write_file(
            dir.path(),
            "package.json",
            r#"{"name": "root", "workspaces": ["packages/*"]}"#,
        );
        write_file(
            dir.path(),
            "packages/web/package.json",
            r#"{"name": "@scope/web", "version": "1.0.0"}"#,
        );
        write_file(
            dir.path(),
            "packages/api/package.json",
            r#"{"name": "@scope/api", "version": "1.0.0"}"#,
        );

        let packages = discover_packages(dir.path());
        assert_eq!(packages.len(), 2);
        assert_eq!(packages[0].name, "@scope/api");
        assert_eq!(packages[1].name, "@scope/web");
    }

    // ── Deno workspace ──────────────────────────────────────

    #[test]
    fn deno_workspace_discovered() {
        let dir = tempfile::tempdir().unwrap();
        write_file(
            dir.path(),
            "deno.json",
            r#"{"workspace": ["libs/core", "libs/utils"]}"#,
        );
        write_file(
            dir.path(),
            "libs/core/deno.json",
            r#"{"name": "core", "version": "1.0.0"}"#,
        );
        write_file(
            dir.path(),
            "libs/utils/deno.json",
            r#"{"name": "utils", "version": "0.5.0"}"#,
        );

        let packages = discover_packages(dir.path());
        assert_eq!(packages.len(), 2);
        assert_eq!(packages[0].name, "core");
        assert_eq!(packages[1].name, "utils");
    }

    #[test]
    fn deno_workspace_with_members_object() {
        let dir = tempfile::tempdir().unwrap();
        write_file(
            dir.path(),
            "deno.json",
            r#"{"workspace": {"members": ["libs/core"]}}"#,
        );
        write_file(dir.path(), "libs/core/deno.json", r#"{"name": "core"}"#);

        let packages = discover_packages(dir.path());
        assert_eq!(packages.len(), 1);
        assert_eq!(packages[0].name, "core");
    }

    // ── Plain directory scan ────────────────────────────────

    #[test]
    fn plain_scan_discovers_version_files() {
        let dir = tempfile::tempdir().unwrap();
        write_file(dir.path(), "crates/alpha/VERSION", "0.1.0");
        write_file(
            dir.path(),
            "crates/beta/Cargo.toml",
            "[package]\nname = \"beta\"\n",
        );

        let packages = discover_packages(dir.path());
        assert_eq!(packages.len(), 2);
        assert_eq!(packages[0].name, "alpha");
        assert_eq!(packages[1].name, "beta");
    }

    #[test]
    fn plain_scan_ignores_dirs_without_version_files() {
        let dir = tempfile::tempdir().unwrap();
        write_file(dir.path(), "crates/alpha/VERSION", "0.1.0");
        std::fs::create_dir_all(dir.path().join("crates/empty")).unwrap();

        let packages = discover_packages(dir.path());
        assert_eq!(packages.len(), 1);
        assert_eq!(packages[0].name, "alpha");
    }

    // ── Priority ────────────────────────────────────────────

    #[test]
    fn cargo_takes_precedence_over_plain_scan() {
        let dir = tempfile::tempdir().unwrap();
        write_file(
            dir.path(),
            "Cargo.toml",
            r#"
[workspace]
members = ["crates/core"]
"#,
        );
        write_file(
            dir.path(),
            "crates/core/Cargo.toml",
            r#"
[package]
name = "core"
version = "0.1.0"
"#,
        );
        // Also has a VERSION file — should be ignored since Cargo wins
        write_file(dir.path(), "crates/core/VERSION", "0.1.0");
        write_file(dir.path(), "packages/extra/VERSION", "0.2.0");

        let packages = discover_packages(dir.path());
        // Only Cargo members, not the plain scan
        assert_eq!(packages.len(), 1);
        assert_eq!(packages[0].name, "core");
    }

    // ── Edge cases ──────────────────────────────────────────

    #[test]
    fn empty_workspace_returns_empty() {
        let dir = tempfile::tempdir().unwrap();
        let packages = discover_packages(dir.path());
        assert!(packages.is_empty());
    }

    #[test]
    fn no_overrides_on_discovered_packages() {
        let dir = tempfile::tempdir().unwrap();
        write_file(dir.path(), "crates/alpha/VERSION", "0.1.0");

        let packages = discover_packages(dir.path());
        assert!(packages[0].scheme.is_none());
        assert!(packages[0].version_files.is_none());
        assert!(packages[0].changelog.is_none());
    }
}
