//! The files in which a single-package bump writes versions.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use standard_version::{CustomVersionFile, DetectedFile, RegexVersionFile, VersionFile};

use crate::ecosystem::{self, PackageVersions, RootManifest};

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
    /// The lock files in the root that the plan names.
    root_locks: Vec<String>,
    /// The warnings about dependencies that the bump cannot update.
    pub(super) warnings: Vec<String>,
}

impl VersionFiles {
    /// Plan the writes of `new_version` in `root`.
    pub(super) fn plan(
        root: &Path,
        custom_files: &[CustomVersionFile],
        packages: &PackageVersions,
        new_version: &str,
    ) -> Self {
        let detected = ecosystem::dry_run_version_files(root, custom_files, packages);
        let target_of =
            |file: &DetectedFile| normal(file.path.strip_prefix(root).unwrap_or(&file.path));
        let built_in = ecosystem::dry_run_version_files(root, &[], packages);
        let built_in: Vec<String> = built_in.iter().map(target_of).collect();
        let versions: BTreeMap<String, String> = detected
            .iter()
            .filter_map(|file| {
                let target = target_of(file);
                let bytes = std::fs::read(&file.path).ok()?;
                let content = match configured_plain_file(&target, &bytes, custom_files) {
                    Some(entries) => preview_entries(&entries, &bytes, new_version)?,
                    None => {
                        let updated = preview_version_file(&target, &bytes, new_version, packages)?;
                        let entries = custom_files.iter();
                        let entries: Vec<_> = entries
                            .filter(|entry| normal(&entry.path) == target)
                            .collect();
                        // Without a matching entry, the bump updates each `VERSION` file.
                        let is_plain = Path::new(&target).ends_with("VERSION");
                        let is_built_in = is_plain || built_in.contains(&target);
                        let content = if is_built_in {
                            updated.as_bytes()
                        } else {
                            &bytes
                        };
                        preview_entries(&entries, content, new_version)?
                    }
                };
                Some((target, content))
            })
            .collect();
        let (dependencies, warnings) = ecosystem::CrateVersions::read(root, &[])
            .preview(|manifest| versions.get(&normal(manifest)).cloned());
        let dependencies = dependencies
            .into_iter()
            .map(|(manifest, content)| (normal(&manifest), content))
            .collect();
        Self {
            root_locks: ecosystem::dry_run_lock_file_names(root, custom_files),
            detected,
            versions,
            dependencies,
            warnings,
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

    /// The lock files that the plan names: the ones of the ecosystems in the root, and
    /// the nested `Cargo.lock` files of changed dependencies.
    pub(super) fn lock_files(&self, root: &Path) -> Vec<String> {
        let mut files = self.root_locks.clone();
        let manifests: Vec<PathBuf> = self.dependencies.keys().map(PathBuf::from).collect();
        files.extend(ecosystem::nested_lock_files(root, &manifests));
        files
    }
}

/// `path` without `.` components.
fn normal(path: &Path) -> String {
    let parts = path.components();
    let path: PathBuf = parts.filter(|part| *part != Component::CurDir).collect();
    path.to_string_lossy().into_owned()
}

/// The entries that update the `VERSION` file `target`, if there are any.
fn configured_plain_file<'a>(
    target: &str,
    bytes: &[u8],
    custom_files: &'a [CustomVersionFile],
) -> Option<Vec<&'a CustomVersionFile>> {
    let is_plain = Path::new(target).file_name()? == "VERSION";
    let entries = custom_files.iter();
    let entries: Vec<_> = entries
        .filter(|file| normal(&file.path) == target)
        .collect();
    let content = std::str::from_utf8(bytes).ok()?;
    let has_match = entries
        .iter()
        .any(|entry| RegexVersionFile::new(entry).is_ok_and(|engine| engine.detect(content)));
    (is_plain && has_match).then_some(entries)
}

/// The content after the update by each of `entries`.
fn preview_entries(
    entries: &[&CustomVersionFile],
    bytes: &[u8],
    new_version: &str,
) -> Option<String> {
    let mut content = std::str::from_utf8(bytes).ok()?.to_string();
    for entry in entries {
        let engine = RegexVersionFile::new(entry).ok()?;
        if engine.detect(&content) {
            content = engine.write_version(&content, new_version).ok()?;
        }
    }
    Some(content)
}

fn preview_version_file(
    target: &str,
    bytes: &[u8],
    new_version: &str,
    packages: &PackageVersions,
) -> Option<String> {
    let content = std::str::from_utf8(bytes).ok()?;
    let engine: Box<dyn VersionFile> = match target {
        "Cargo.toml" => Box::new(RootManifest::new(packages)),
        _ if target.ends_with("/Cargo.toml") => Box::new(standard_version::CargoVersionFile),
        "deno.json" | "deno.jsonc" => Box::new(standard_version::DenoVersionFile),
        "gradle.properties" => Box::new(standard_version::GradleVersionFile),
        "package.json" => Box::new(standard_version::JsonVersionFile),
        "project.json" => Box::new(standard_version::ProjectJsonVersionFile),
        "project.toml" => Box::new(standard_version::ProjectTomlVersionFile),
        "project.yaml" => Box::new(standard_version::ProjectYamlVersionFile),
        "pubspec.yaml" => Box::new(standard_version::PubspecVersionFile),
        "pyproject.toml" => Box::new(standard_version::PyprojectVersionFile),
        _ if target == "VERSION" || target.ends_with("/VERSION") => {
            Box::new(standard_version::PlainVersionFile)
        }
        _ => return None,
    };
    engine.write_version(content, new_version).ok()
}
