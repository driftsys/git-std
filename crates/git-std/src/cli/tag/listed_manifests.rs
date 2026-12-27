//! The manifests of a Cargo workspace member that `version_files` lists.

use super::types::{refuse, require};
use crate::ecosystem::built_in_version;
use anyhow::Result;
use standard_version::{CustomVersionFile, DenoVersionFile, RegexVersionFile, VersionFile};
use std::path::Path;

/// Stands for a version that no file has.
const PROBE: &str = "0.0.0-git-std-probe";

/// Check the version of the manifest `path` in `workspace`, if one of the matches of
/// `source` is this version. The bump writes only the first match, which can be another
/// field. An entry that never finds the version of the manifest is for another field.
pub(super) fn check(
    path: &Path,
    workspace: &Path,
    source: &CustomVersionFile,
    release_version: &str,
) -> Result<()> {
    // `Cargo.toml` is always checked. A `VERSION` file has only one version.
    if path.ends_with("Cargo.toml") || path.ends_with("VERSION") {
        return Ok(());
    }
    // The check of the entry refuses a file that it cannot read, or skips it.
    let Ok(content) = std::fs::read_to_string(path) else {
        return Ok(());
    };
    let Some(version) = manifest_version(path, &content) else {
        return Ok(());
    };
    let engine = RegexVersionFile::new(source).map_err(|e| refuse(e.to_string()))?;
    let is_version = engine.places(&content).into_iter().any(|place| {
        let mut changed = content.clone();
        changed.replace_range(place, PROBE);
        manifest_version(path, &changed).is_some_and(|version| version.contains(PROBE))
    });
    let file = path.strip_prefix(workspace).unwrap_or(path).display();
    require(
        !is_version || version == release_version,
        format!("version mismatch in {file}: expected {release_version}, found {version}"),
    )
}

/// The version of the manifest, without the comment and the build number that a YAML file
/// can have. A `package.json` that is not strict JSON can have one too.
fn manifest_version(path: &Path, content: &str) -> Option<String> {
    let path = if path.ends_with("project.yml") {
        Path::new("project.yaml")
    } else {
        path
    };
    let version = built_in_version(path, content).or_else(|| {
        let is_package_json = path.ends_with("package.json");
        is_package_json.then(|| DenoVersionFile.read_version(content))?
    })?;
    let version = version.split_whitespace().next()?;
    let version = if path.ends_with("pubspec.yaml") {
        version.split('+').next()?
    } else {
        version
    };
    Some(version.trim_matches(['"', '\'']).to_string())
}
