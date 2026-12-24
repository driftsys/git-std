//! The files in which a single-package bump writes versions.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use standard_version::{CustomVersionFile, DetectedFile, VersionFile};

use crate::ecosystem;

/// Shown for a manifest in which only dependencies change.
pub(super) const DEPENDENCIES: &str = "dependencies updated";

/// The planned writes of versions. All targets are relative to the root.
pub struct VersionFiles {
    /// The files that hold the version of the project.
    pub detected: Vec<DetectedFile>,
    /// The new content of the files in `detected`, if it can be predicted.
    versions: BTreeMap<String, String>,
    /// The new content of the manifests with changed dependencies on local
    /// crates.
    dependencies: BTreeMap<String, String>,
}

impl VersionFiles {
    /// Plan the writes of `new_version` in `root`.
    pub(super) fn plan(root: &Path, custom_files: &[CustomVersionFile], new_version: &str) -> Self {
        let detected = ecosystem::dry_run_version_files(root, custom_files);
        let versions: BTreeMap<String, String> = detected
            .iter()
            .filter_map(|file| {
                let target = file.path.strip_prefix(root).unwrap_or(&file.path);
                let target = normal(target);
                let bytes = std::fs::read(&file.path).ok()?;
                let content = preview_version_file(&target, &bytes, new_version)?;
                Some((target, content))
            })
            .collect();
        let dependencies = ecosystem::CrateVersions::read(root, &[])
            .preview(|manifest| versions.get(&normal(manifest)).cloned())
            .into_iter()
            .map(|(manifest, content)| (normal(&manifest), content))
            .collect();
        Self {
            detected,
            versions,
            dependencies,
        }
    }

    /// The new content of `target`, if it can be predicted.
    pub(super) fn new_content(&self, target: &str) -> Option<&str> {
        let target = normal(Path::new(target));
        let content = self.dependencies.get(&target);
        content
            .or_else(|| self.versions.get(&target))
            .map(String::as_str)
    }

    /// The manifests in which dependencies change, but no version, with their
    /// new content.
    pub(super) fn only_dependencies(&self) -> impl Iterator<Item = (&String, &String)> {
        self.dependencies
            .iter()
            .filter(|(manifest, _)| !self.versions.contains_key(*manifest))
    }

    /// The lock files that the bump syncs in `root`.
    pub(super) fn lock_files(&self, root: &Path) -> Vec<String> {
        let mut files = ecosystem::dry_run_lock_file_names(root);
        let manifests: Vec<PathBuf> = self.dependencies.keys().map(PathBuf::from).collect();
        files.extend(ecosystem::nested_lock_files(root, &manifests));
        files
    }
}

/// `path` without `.` components.
fn normal(path: &Path) -> String {
    let path: PathBuf = path.components().collect();
    path.to_string_lossy().into_owned()
}

fn preview_version_file(target: &str, bytes: &[u8], new_version: &str) -> Option<String> {
    let content = std::str::from_utf8(bytes).ok()?;
    if target == "Cargo.toml" {
        return crate::ecosystem::preview_workspace_manifest(content, new_version);
    }
    let engine: Box<dyn VersionFile> = match target {
        _ if target.ends_with("/Cargo.toml") => Box::new(standard_version::CargoVersionFile),
        "deno.json" | "deno.jsonc" => Box::new(standard_version::DenoVersionFile),
        "gradle.properties" => Box::new(standard_version::GradleVersionFile),
        "package.json" => Box::new(standard_version::JsonVersionFile),
        "project.json" => Box::new(standard_version::ProjectJsonVersionFile),
        "project.toml" => Box::new(standard_version::ProjectTomlVersionFile),
        "project.yaml" => Box::new(standard_version::ProjectYamlVersionFile),
        "pubspec.yaml" => Box::new(standard_version::PubspecVersionFile),
        "pyproject.toml" => Box::new(standard_version::PyprojectVersionFile),
        "VERSION" => Box::new(standard_version::PlainVersionFile),
        _ => return None,
    };
    engine.write_version(content, new_version).ok()
}
