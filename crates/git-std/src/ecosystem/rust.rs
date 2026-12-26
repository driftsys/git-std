//! Rust ecosystem — Cargo.

use std::path::Path;

use standard_version::{CargoVersionFile, UpdateResult, VersionFile};

use super::readable::read_member;
use super::workspace_deps::{dependency_version, update_workspace_deps};
use super::{
    Ecosystem, PackageVersions, SyncOutcome, VersionFileFailure, WriteOutcome, file_io,
    native_write, try_sync,
};

pub struct Rust;

/// Discover workspace manifests that the native writer updates.
pub(super) fn detect_workspace_manifests(root: &Path) -> Vec<standard_version::DetectedFile> {
    let Ok(content) = std::fs::read_to_string(root.join("Cargo.toml")) else {
        return Vec::new();
    };
    let Ok(document) = toml::from_str::<toml::Value>(&content) else {
        return Vec::new();
    };
    let Some(members) = document
        .get("workspace")
        .and_then(|workspace| workspace.get("members"))
        .and_then(toml::Value::as_array)
    else {
        return Vec::new();
    };

    let mut detected = Vec::new();
    if updated_manifest(&content, "__git_std_preview_version__", false)
        .is_some_and(|updated| updated != content)
    {
        detected.push(standard_version::DetectedFile {
            path: root.join("Cargo.toml"),
            name: CargoVersionFile.name().to_string(),
            old_version: CargoVersionFile.read_version(&content).unwrap_or_default(),
        });
    }
    for member in members.iter().filter_map(toml::Value::as_str) {
        let pattern = root.join(member).join("Cargo.toml");
        let Ok(entries) = glob::glob(&pattern.to_string_lossy()) else {
            continue;
        };
        for path in entries.flatten() {
            let Ok(content) = std::fs::read_to_string(&path) else {
                continue;
            };
            if is_publish_false(&content) {
                continue;
            }
            if !CargoVersionFile.detect(&content) {
                continue;
            }
            if let Some(old_version) = CargoVersionFile.read_version(&content) {
                detected.push(standard_version::DetectedFile {
                    path,
                    name: CargoVersionFile.name().to_string(),
                    old_version,
                });
            }
        }
    }
    detected.sort_by(|left, right| left.path.cmp(&right.path));
    detected
}

/// Native workspace-aware version writer.
///
/// Handles both:
/// - Single-crate manifests: updates `[package] version`.
/// - Workspace manifests: updates `[workspace.package] version` (if present),
///   each member crate that carries a pinned (non-inherited) version, and
///   `[workspace.dependencies]` entries that are local path deps.
///
/// Members that use `version.workspace = true` are silently skipped — their
/// version is inherited from `[workspace.package]` and must not be
/// independently overridden. Members listed in `packages` are skipped too.
/// With `packages`, an entry changes only if the version of its crate does.
fn workspace_native_write(
    root: &Path,
    new_version: &str,
    packages: &PackageVersions,
) -> Result<WriteOutcome, VersionFileFailure> {
    let root_cargo = root.join("Cargo.toml");

    let root_content = match std::fs::read_to_string(&root_cargo) {
        Ok(c) => c,
        // `native_write` reports the error.
        Err(_) => return native_write(root, &CargoVersionFile, new_version),
    };

    // Parse to discover workspace members. Fall back to single-crate path on
    // any parse error.
    let parsed: toml::Value = match toml::from_str(&root_content) {
        Ok(v) => v,
        Err(_) => return native_write(root, &CargoVersionFile, new_version),
    };

    let members: Vec<String> = parsed
        .get("workspace")
        .and_then(|w| w.get("members"))
        .and_then(|m| m.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();

    if members.is_empty() && packages.is_empty() {
        // Single crate — update root manifest only.
        return native_write(root, &CargoVersionFile, new_version);
    }

    let mut results: Vec<UpdateResult> = Vec::new();

    // Update root manifest ([workspace.package] or [package] if present).
    if let WriteOutcome::Fallback { results: r } =
        native_write(root, &CargoVersionFile, new_version)?
    {
        results.extend(r);
    }

    // Update each workspace member that carries a pinned version.
    let mut has_packages = false;
    for pattern in &members {
        let glob_pat = root.join(pattern).join("Cargo.toml");
        let entries = match glob::glob(&glob_pat.to_string_lossy()) {
            Ok(e) => e,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            if entry.parent().is_some_and(|dir| packages.contains(dir)) {
                has_packages = true;
                continue;
            }
            update_member_crate(&entry, new_version, &mut results)?;
        }
    }

    // Update [workspace.dependencies] entries of local crates.
    // Re-read root content after the [workspace.package] rewrite above.
    let root_content_after = std::fs::read_to_string(&root_cargo).unwrap_or(root_content);
    let workspace_version = toml::from_str::<toml::Value>(&root_content_after)
        .ok()
        .and_then(|manifest| {
            let version = manifest.get("workspace")?.get("package")?.get("version")?;
            version.as_str().map(str::to_string)
        });
    let inherited = workspace_version
        .as_deref()
        .filter(|version| *version == new_version);
    let version_of = |path: &str| {
        dependency_version(
            &root.join(path),
            Some(new_version),
            inherited,
            packages,
            &results,
        )
    };
    if let Some(updated) = update_workspace_deps(&root_content_after, &parsed, version_of, true) {
        file_io::write(&root_cargo, &updated)?;
        if !results.iter().any(|result| result.path == root_cargo) {
            // Ensure the root manifest path is tracked even when another
            // workspace member was also updated and [workspace.package] has
            // no version field.
            results.push(UpdateResult {
                path: root_cargo.clone(),
                name: CargoVersionFile.name().to_string(),
                old_version: String::new(),
                new_version: new_version.to_string(),
                extra: None,
            });
        }
    }

    Ok(if results.is_empty() && !has_packages {
        WriteOutcome::NotDetected
    } else {
        WriteOutcome::Fallback { results }
    })
}

/// Preview the root Cargo manifest bytes produced by the workspace writer.
pub(crate) fn preview_workspace_manifest(content: &str, new_version: &str) -> Option<String> {
    updated_manifest(content, new_version, true)
}

/// The manifest after the update. `is_reported` gives a warning for each entry that
/// must be updated by hand.
fn updated_manifest(content: &str, new_version: &str, is_reported: bool) -> Option<String> {
    let parsed: toml::Value = toml::from_str(content).ok()?;
    let has_members = parsed
        .get("workspace")
        .and_then(|workspace| workspace.get("members"))
        .and_then(toml::Value::as_array)
        .is_some_and(|members| !members.is_empty());
    if !has_members {
        return CargoVersionFile.write_version(content, new_version).ok();
    }

    let version_updated = CargoVersionFile
        .write_version(content, new_version)
        .unwrap_or_else(|_| content.to_string());
    let version_of = |_: &str| Some(new_version.to_string());
    let updated = update_workspace_deps(&version_updated, &parsed, version_of, is_reported);
    Some(updated.unwrap_or(version_updated))
}

/// Return `true` if the manifest contains `publish = false` in its
/// `[package]` section — such crates are never published to crates.io and
/// must not have their version dragged along with the workspace.
pub(super) fn is_publish_false(content: &str) -> bool {
    let publish = package_field(content, "publish");
    publish.is_some_and(|publish| publish.as_bool() == Some(false))
}

/// The value of `field` in `[package]`, if the manifest is valid.
pub(super) fn package_field(content: &str, field: &str) -> Option<toml::Value> {
    let manifest: toml::Table = content.parse().ok()?;
    manifest.get("package")?.get(field).cloned()
}

/// Try to update a single member crate's `Cargo.toml`.
///
/// Silently skips the file if it has no pinned `version` field (e.g. uses
/// `version.workspace = true`).
fn update_member_crate(
    path: &Path,
    new_version: &str,
    results: &mut Vec<UpdateResult>,
) -> Result<(), VersionFileFailure> {
    let Some(content) = read_member(path)? else {
        return Ok(());
    };

    // Skip crates with `publish = false` — they have their own release cycle
    // and must not be dragged along with the workspace version.
    if is_publish_false(&content) {
        return Ok(());
    }

    // read_version returns None when there is no pinned version field
    // (including version.workspace = true after the toml_helpers fix).
    let old_version = match CargoVersionFile.read_version(&content) {
        Some(v) => v,
        None => return Ok(()),
    };

    let updated = match CargoVersionFile.write_version(&content, new_version) {
        Ok(u) => u,
        Err(_) => return Ok(()),
    };

    let new_ver = CargoVersionFile
        .read_version(&updated)
        .unwrap_or_else(|| new_version.to_string());

    // The root manifest is already updated if the workspace lists its root.
    if old_version == new_ver && results.iter().any(|result| result.path == path) {
        return Ok(());
    }

    file_io::write(path, &updated)?;

    results.push(UpdateResult {
        path: path.to_path_buf(),
        name: CargoVersionFile.name().to_string(),
        old_version,
        new_version: new_ver,
        extra: None,
    });
    Ok(())
}

impl Ecosystem for Rust {
    fn name(&self) -> &'static str {
        "rust"
    }

    fn detect(&self, root: &Path) -> bool {
        root.join("Cargo.toml").exists()
    }

    fn version_files(&self) -> &[&str] {
        &["Cargo.toml"]
    }

    fn write_version(
        &self,
        root: &Path,
        new_version: &str,
    ) -> Result<WriteOutcome, VersionFileFailure> {
        workspace_native_write(root, new_version, &PackageVersions::default())
    }

    fn write_root_version(
        &self,
        root: &Path,
        new_version: &str,
        packages: &PackageVersions,
    ) -> Result<WriteOutcome, VersionFileFailure> {
        workspace_native_write(root, new_version, packages)
    }

    fn sync_lock(&self, root: &Path) -> Vec<SyncOutcome> {
        vec![try_sync(
            root,
            "Cargo.lock",
            "cargo",
            &["update", "--workspace"],
        )]
    }

    fn lock_files(&self) -> &[&str] {
        &["Cargo.lock"]
    }

    fn version_file_engine(&self) -> Option<Box<dyn VersionFile>> {
        Some(Box::new(CargoVersionFile))
    }
}
