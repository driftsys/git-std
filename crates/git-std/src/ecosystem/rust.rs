//! Rust ecosystem — Cargo.

use std::path::Path;

use standard_version::{CargoVersionFile, UpdateResult, VersionFile};

use super::members::member_manifests;
use super::readable::read_member;
use super::syntax::readable_toml;
use super::{
    Ecosystem, PackageVersions, RootManifest, SyncOutcome, VersionFileFailure, WriteOutcome,
    file_io, native_write, try_sync,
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
    let members = document
        .get("workspace")
        .and_then(|workspace| workspace.get("members"));
    if members.and_then(toml::Value::as_array).is_none() {
        return Vec::new();
    }
    let mut detected = Vec::new();
    if CargoVersionFile.detect(&content) {
        detected.push(standard_version::DetectedFile {
            path: root.join("Cargo.toml"),
            name: CargoVersionFile.name().to_string(),
            old_version: CargoVersionFile.read_version(&content).unwrap_or_default(),
        });
    }
    for path in member_manifests(root) {
        let Ok(member) = std::fs::read_to_string(&path) else {
            continue;
        };
        if is_private(&member, &content) || !CargoVersionFile.detect(&member) {
            continue;
        }
        if let Some(old_version) = CargoVersionFile.read_version(&member) {
            detected.push(standard_version::DetectedFile {
                path,
                name: CargoVersionFile.name().to_string(),
                old_version,
            });
        }
    }
    detected.sort_by(|left, right| left.path.cmp(&right.path));
    detected
}

/// Native workspace-aware version writer.
///
/// Handles both:
/// - Single-crate manifests: updates `[package] version`.
/// - Workspace manifests: updates `[package] version` or `[workspace.package]
///   version`, and each member crate that carries a pinned (non-inherited)
///   version. [`RootManifest`] tells when both versions of the root get it.
///
/// Members that use `version.workspace = true` are silently skipped — their
/// version is inherited from `[workspace.package]` and must not be
/// independently overridden. Members listed in `packages` are skipped too.
/// [`CrateVersions`](super::CrateVersions) updates the dependencies.
fn workspace_native_write(
    root: &Path,
    new_version: &str,
    packages: &PackageVersions,
) -> Result<WriteOutcome, VersionFileFailure> {
    let root_cargo = root.join("Cargo.toml");
    let engine = RootManifest::new(packages);

    let root_content = match std::fs::read_to_string(&root_cargo) {
        Ok(c) => c,
        // `native_write` reports the error.
        Err(_) => return native_write(root, &engine, new_version),
    };

    // Parse to discover workspace members. Fall back to single-crate path on
    // any parse error.
    let parsed: toml::Value = match toml::from_str(&root_content) {
        Ok(v) => v,
        Err(_) => return native_write(root, &engine, new_version),
    };

    let members = parsed
        .get("workspace")
        .and_then(|workspace| workspace.get("members"))
        .and_then(toml::Value::as_array);

    if members.is_none_or(Vec::is_empty) && packages.is_empty() {
        // Single crate — update root manifest only.
        return native_write(root, &engine, new_version);
    }

    let mut results: Vec<UpdateResult> = Vec::new();

    // Update the version or the two versions of the root manifest.
    if let WriteOutcome::Fallback { results: r } = native_write(root, &engine, new_version)? {
        results.extend(r);
    }

    // Update each workspace member that carries a pinned version.
    let mut has_packages = false;
    for manifest in member_manifests(root) {
        if manifest.parent().is_some_and(|dir| packages.contains(dir)) {
            has_packages = true;
            continue;
        }
        update_member_crate(&manifest, &root_content, new_version, &mut results)?;
    }

    Ok(if results.is_empty() && !has_packages {
        WriteOutcome::NotDetected
    } else {
        WriteOutcome::Fallback { results }
    })
}

/// Whether the crate with the manifest `content` has `publish = false`, also from the
/// workspace with the manifest `workspace`. Such crates are never published to
/// crates.io and must not get the version of the workspace.
pub(crate) fn is_private(content: &str, workspace: &str) -> bool {
    let Some(publish) = package_field(content, "publish") else {
        return false;
    };
    let is_inherited = publish.get("workspace").and_then(toml::Value::as_bool);
    if is_inherited != Some(true) {
        return publish.as_bool() == Some(false);
    }
    let workspace: toml::Table = workspace.parse().unwrap_or_default();
    let package = workspace.get("workspace").and_then(|w| w.get("package"));
    let publish = package.and_then(|package| package.get("publish"));
    publish.and_then(toml::Value::as_bool) == Some(false)
}

/// The value of `field` in `[package]`. In a manifest that is not valid TOML, this uses
/// the parts that the parser can read.
pub(super) fn package_field(content: &str, field: &str) -> Option<toml::Value> {
    readable_toml(content).get("package")?.get(field).cloned()
}

/// Try to update a single member crate's `Cargo.toml`.
///
/// Silently skips the file if it has no pinned `version` field (e.g. uses
/// `version.workspace = true`). `workspace` is the manifest of the workspace.
fn update_member_crate(
    path: &Path,
    workspace: &str,
    new_version: &str,
    results: &mut Vec<UpdateResult>,
) -> Result<(), VersionFileFailure> {
    let Some(content) = read_member(path, workspace)? else {
        return Ok(());
    };

    // Skip crates with `publish = false` — they have their own release cycle
    // and must not get the version of the workspace.
    if is_private(&content, workspace) {
        return Ok(());
    }

    // read_version returns None when there is no pinned version field
    // (including version.workspace = true).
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

    fn lock_files(&self, _root: &Path) -> Vec<&'static str> {
        vec!["Cargo.lock"]
    }

    fn version_file_engine(&self) -> Option<Box<dyn VersionFile>> {
        Some(Box::new(CargoVersionFile))
    }
}
