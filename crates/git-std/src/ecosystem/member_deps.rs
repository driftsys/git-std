//! Versions in the dependency tables of the Cargo crates of a repository.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::packages::canonical;
use super::requirements::{path_dependencies, shared_dependencies, update_requirements};
use super::{VersionFileFailure, file_io};
use crate::config::is_excluded;
use crate::{git, ui};

/// The Cargo manifests of a repository and the versions of their crates before
/// a bump.
pub(crate) struct CrateVersions {
    root: PathBuf,
    /// The version of the crate in each directory, if it has one.
    by_dir: BTreeMap<PathBuf, Option<String>>,
}

impl CrateVersions {
    /// Read the manifests in `root` and in `packages`, then the members of each
    /// workspace and the paths of the dependencies. Only files that Git tracks
    /// count, because a bump can commit no others.
    pub(crate) fn read(root: &Path, packages: &[PathBuf]) -> Self {
        let root = canonical(root);
        let tracked: BTreeSet<PathBuf> = git::tracked_files(&root, "Cargo.toml")
            .unwrap_or_default()
            .into_iter()
            .map(|file| root.join(file))
            // A symbolic link can name a file outside the repository.
            .filter(|file| canonical(file).starts_with(&root))
            .collect();
        let mut pending = vec![root.clone()];
        pending.extend(packages.iter().map(|dir| canonical(dir)));
        let mut by_dir = BTreeMap::new();
        while let Some(dir) = pending.pop() {
            let manifest = dir.join("Cargo.toml");
            if by_dir.contains_key(&dir) || !tracked.contains(&manifest) {
                continue;
            }
            let Ok(content) = std::fs::read_to_string(&manifest) else {
                continue;
            };
            pending.extend(workspace_members(&dir, &content, &tracked));
            let content_of = |dir: &Path| std::fs::read_to_string(dir.join("Cargo.toml")).ok();
            pending.extend(owning_workspace(&root, &dir, &content_of));
            let mut entries = path_dependencies(&content);
            entries.extend(shared_dependencies(&content));
            let paths = entries.iter().map(|entry| dir.join(&entry.path));
            pending.extend(paths.map(|path| canonical(&path)));
            by_dir.insert(dir, None);
        }
        let mut crates = Self { root, by_dir };
        let versions: Vec<Option<String>> = crates
            .by_dir
            .keys()
            .map(|dir| crates.version(dir, &|manifest| crates.read_manifest(manifest)))
            .collect();
        for (version, new) in crates.by_dir.values_mut().zip(versions) {
            *version = new;
        }
        crates
    }

    /// The version of the crate in `dir` before the bump, if it has one.
    pub(crate) fn version_in(&self, dir: &Path) -> Option<&str> {
        self.by_dir.get(&canonical(dir))?.as_deref()
    }

    /// Write the new version of each crate that changed into the dependencies
    /// of the other crates. Returns the changed manifests, relative to the root.
    pub(crate) fn update_dependencies(&self) -> Result<Vec<PathBuf>, VersionFileFailure> {
        let (updates, mismatches) = self.updates(&|manifest| self.read_manifest(manifest));
        for mismatch in mismatches {
            ui::warning(&mismatch);
        }
        for (manifest, content) in &updates {
            file_io::write(&self.root.join(manifest), content)?;
        }
        Ok(updates.into_iter().map(|(manifest, _)| manifest).collect())
    }

    /// The manifests that [`Self::update_dependencies`] would change, with their
    /// new content. `written` gives the content of a manifest after the bump
    /// wrote the versions, or `None` if it does not write this manifest. Also the
    /// warnings of the update.
    pub(crate) fn preview(
        &self,
        written: impl Fn(&Path) -> Option<String>,
    ) -> (Vec<(PathBuf, String)>, Vec<String>) {
        self.updates(&|manifest| written(manifest).or_else(|| self.read_manifest(manifest)))
    }

    fn read_manifest(&self, manifest: &Path) -> Option<String> {
        std::fs::read_to_string(self.root.join(manifest)).ok()
    }

    /// The path of the manifest in `dir`, relative to the root.
    fn manifest_in(&self, dir: &Path) -> PathBuf {
        let dir = dir.strip_prefix(&self.root).unwrap_or(dir);
        dir.join("Cargo.toml")
    }

    /// The manifests with changed dependencies and their new content, and a
    /// message for each requirement and linked manifest that must be updated by hand.
    fn updates(
        &self,
        content_of: &dyn Fn(&Path) -> Option<String>,
    ) -> (Vec<(PathBuf, String)>, Vec<String>) {
        let changed: BTreeMap<&PathBuf, String> = self
            .by_dir
            .iter()
            .filter_map(|(dir, old)| Some((dir, old, self.version(dir, content_of)?)))
            .filter(|(_, old, new)| old.as_ref() != Some(new))
            .map(|(dir, _, new)| (dir, new))
            .collect();
        let mut updates = Vec::new();
        let mut messages = Vec::new();
        for dir in self.by_dir.keys() {
            let manifest = self.manifest_in(dir);
            let Some(content) = content_of(&manifest) else {
                continue;
            };
            let version_of = |path: &str| changed.get(&canonical(&dir.join(path))).cloned();
            let (updated, mismatches) = update_requirements(&content, version_of);
            let name = manifest.display().to_string();
            messages.extend(mismatches.iter().map(|text| format!("{name}: {text}")));
            if updated == content {
                continue;
            }
            // A write changes the target, which Git does not add at this path.
            if self.root.join(&manifest).is_symlink() {
                let text = "symbolic link, so its dependencies are not updated";
                messages.push(format!("{name}: {text}"));
            } else {
                updates.push((manifest, updated));
            }
        }
        (updates, messages)
    }

    /// The version of the crate in `dir`. An inherited version is the one of
    /// the workspace that the crate names, or of the nearest one.
    fn version(&self, dir: &Path, content_of: &dyn Fn(&Path) -> Option<String>) -> Option<String> {
        let content_in = |dir: &Path| content_of(&self.manifest_in(dir));
        let parse = |dir: &Path| toml::from_str::<toml::Value>(&content_in(dir)?).ok();
        let manifest = parse(dir)?;
        let version = manifest.get("package")?.get("version")?;
        if let Some(version) = version.as_str() {
            return Some(version.to_string());
        }
        let workspace = parse(&owning_workspace(&self.root, dir, &content_in)?)?;
        let workspace = workspace.get("workspace")?;
        let version = workspace.get("package")?.get("version")?;
        version.as_str().map(str::to_string)
    }
}

/// The directory of the workspace that the crate in `dir` names, or of the
/// nearest one inside `root`. `content_in` gives the manifest in a directory.
fn owning_workspace(
    root: &Path,
    dir: &Path,
    content_in: &dyn Fn(&Path) -> Option<String>,
) -> Option<PathBuf> {
    let parse = |dir: &Path| toml::from_str::<toml::Value>(&content_in(dir)?).ok();
    let manifest = parse(dir)?;
    let named = manifest
        .get("package")
        .and_then(|package| package.get("workspace")?.as_str());
    if let Some(path) = named {
        return Some(canonical(&dir.join(path)));
    }
    dir.ancestors()
        .take_while(|ancestor| ancestor.starts_with(root))
        .find(|ancestor| parse(ancestor).is_some_and(|m| m.get("workspace").is_some()))
        .map(Path::to_path_buf)
}

/// The directories of the members with a manifest in `tracked`, if the manifest
/// in `dir` with this `content` is a workspace.
fn workspace_members(dir: &Path, content: &str, tracked: &BTreeSet<PathBuf>) -> Vec<PathBuf> {
    let manifest: Option<toml::Value> = toml::from_str(content).ok();
    let Some(workspace) = manifest.as_ref().and_then(|m| m.get("workspace")) else {
        return Vec::new();
    };
    let members = workspace.get("members").and_then(toml::Value::as_array);
    let patterns = members
        .into_iter()
        .flatten()
        .filter_map(toml::Value::as_str);
    let mut directories = Vec::new();
    for pattern in patterns {
        let (base, pattern) = without_dots(dir, pattern);
        let Ok(pattern) = glob::Pattern::new(&pattern) else {
            continue;
        };
        let is_member = |member: &&Path| {
            let relative = member.strip_prefix(&base);
            relative.is_ok_and(|path| pattern.matches_path_with(path, MEMBERS))
        };
        let candidates = tracked.iter().filter_map(|manifest| manifest.parent());
        directories.extend(candidates.filter(is_member).map(Path::to_path_buf));
    }
    directories.retain(|member| !is_excluded(dir, workspace, member));
    directories
}

/// A `*` in `members` stands for one directory.
const MEMBERS: glob::MatchOptions = glob::MatchOptions {
    case_sensitive: true,
    require_literal_separator: true,
    require_literal_leading_dot: false,
};

/// Resolve the `.` and `..` components of `pattern`, which is relative to `dir`.
fn without_dots(dir: &Path, pattern: &str) -> (PathBuf, String) {
    let mut base = dir.to_path_buf();
    let mut parts: Vec<&str> = Vec::new();
    for part in pattern.split('/') {
        match part {
            "" | "." => {}
            ".." if parts.pop().is_none() => {
                base.pop();
            }
            ".." => {}
            _ => parts.push(part),
        }
    }
    (base, parts.join("/"))
}
