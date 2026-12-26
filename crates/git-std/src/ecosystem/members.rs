//! The members of a Cargo workspace, and which of them get a new version.

use std::io;
use std::path::{Component, Path, PathBuf};

use standard_version::{CargoVersionFile, CustomVersionFile, RegexVersionFile, VersionFile};

use crate::config::is_excluded;
use crate::git;

use super::packages::canonical;
use super::rust::{is_private, package_field};
use super::{PackageVersions, RootManifest};

/// Stands for the new version, which is not known yet in each place.
pub(super) const PROBE: &str = "0.0.0-git-std-probe";

/// The manifests of the members of the workspace in `root`, without excluded crates.
pub(crate) fn member_manifests(root: &Path) -> Vec<PathBuf> {
    let content = std::fs::read_to_string(root.join("Cargo.toml")).unwrap_or_default();
    let manifest: toml::Table = content.parse().unwrap_or_default();
    let Some(workspace) = manifest.get("workspace") else {
        return Vec::new();
    };
    let members = workspace.get("members").and_then(toml::Value::as_array);
    let members = members
        .into_iter()
        .flatten()
        .filter_map(toml::Value::as_str);
    // A `[` in the path of the repository is not a part of the pattern.
    let escaped = PathBuf::from(glob::Pattern::escape(&root.to_string_lossy()));
    let patterns = members.map(|member| escaped.join(member).join("Cargo.toml"));
    patterns
        .filter_map(|pattern| glob::glob(&pattern.to_string_lossy()).ok())
        .flat_map(|paths| paths.flatten())
        .filter(|path| !is_excluded(root, workspace, path.parent().unwrap_or(root)))
        .collect()
}

/// The directories of the workspace members whose `VERSION` file follows the crate: it
/// has the version of the crate, and the bump of `root` changes that version. This
/// includes a file that cannot be read. Without `root`, the packages, and the crates
/// whose version a package writes.
pub(super) fn with_following_file(
    root: &Path,
    custom_files: &[CustomVersionFile],
    packages: &PackageVersions,
) -> Vec<PathBuf> {
    let root_manifest = root.join("Cargo.toml");
    let before = Workspace {
        root: read_lossy(&root_manifest),
    };
    let after = Workspace {
        root: updated(
            root,
            &root_manifest,
            &before.root,
            Some(&RootManifest::new(packages)),
            custom_files,
        ),
    };
    let top = canonical(&git::workdir(root).unwrap_or_else(|_| root.to_path_buf()));
    let mut directories = Vec::new();
    for manifest in member_manifests(root) {
        let Some(dir) = manifest.parent() else {
            continue;
        };
        if canonical(dir) == canonical(root)
            || packages.contains(dir)
            || !is_tracked(&top, root, dir)
        {
            continue;
        }
        let content = read_lossy(&manifest);
        let is_updated = !is_private(&content, &before.root);
        let engine = is_updated.then_some(&CargoVersionFile as &dyn VersionFile);
        let new_content = updated(root, &manifest, &content, engine, custom_files);
        let Some(version) = before.crate_version(&content) else {
            continue;
        };
        if after.crate_version(&new_content).as_ref() == Some(&version) {
            continue;
        }
        let is_following = match std::fs::read_to_string(dir.join("VERSION")) {
            Ok(content) => content.trim() == version,
            Err(error) => error.kind() != io::ErrorKind::NotFound,
        };
        if is_following {
            directories.push(dir.to_path_buf());
        }
    }
    directories.sort();
    directories.dedup();
    directories
}

struct Workspace {
    /// The content of the root manifest.
    root: String,
}

impl Workspace {
    /// The version of the crate with this manifest. It can come from the workspace.
    fn crate_version(&self, manifest: &str) -> Option<String> {
        let version = package_field(manifest, "version")?;
        if version.is_str() {
            return version.as_str().map(str::to_string);
        }
        let root: toml::Table = self.root.parse().ok()?;
        let version = root.get("workspace")?.get("package")?.get("version")?;
        version.as_str().map(str::to_string)
    }
}

/// A comment can have any encoding.
pub(super) fn read_lossy(path: &Path) -> String {
    let bytes = std::fs::read(path).unwrap_or_default();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// The manifest `path` with `content` after the update by `engine`, if the bump
/// writes it, and by the entries in `custom_files`.
pub(super) fn updated(
    root: &Path,
    path: &Path,
    content: &str,
    engine: Option<&dyn VersionFile>,
    custom_files: &[CustomVersionFile],
) -> String {
    let mut content = content.to_string();
    if let Some(engine) = engine
        && let Ok(updated) = engine.write_version(&content, PROBE)
    {
        content = updated;
    }
    for file in custom_files {
        if canonical(&root.join(&file.path)) == canonical(path)
            && let Ok(engine) = RegexVersionFile::new(file)
            && let Ok(updated) = engine.write_version(&content, PROBE)
        {
            content = updated;
        }
    }
    content
}

/// Whether the repository with the work tree `top` can contain the files in `dir`. It
/// does not track the files behind a link to a directory, or in another repository.
fn is_tracked(top: &Path, root: &Path, dir: &Path) -> bool {
    let Ok(relative) = dir.strip_prefix(root) else {
        return false;
    };
    let mut path = canonical(root);
    for part in relative.components() {
        match part {
            Component::ParentDir => {
                path.pop();
            }
            Component::CurDir => {}
            part => path.push(part),
        }
    }
    let mut directories = path.ancestors().take_while(|path| *path != top);
    path == canonical(dir)
        && path.starts_with(top)
        && !directories.any(|path| path.join(".git").exists())
}
