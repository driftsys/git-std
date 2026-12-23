//! Rust ecosystem — Cargo.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use standard_version::{CargoVersionFile, UpdateResult, VersionFile};

use super::{Ecosystem, PackageVersions, SyncOutcome, WriteOutcome, native_write, try_sync};
use crate::ui;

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
    if preview_workspace_manifest(&content, "__git_std_preview_version__")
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
/// independently overridden. Members listed in `packages` have their own
/// version and are skipped too.
fn workspace_native_write(
    root: &Path,
    new_version: &str,
    packages: &PackageVersions,
) -> WriteOutcome {
    let root_cargo = root.join("Cargo.toml");

    let root_content = match std::fs::read_to_string(&root_cargo) {
        Ok(c) => c,
        Err(_) => return WriteOutcome::NotDetected,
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

    if members.is_empty() {
        // Single crate — update root manifest only.
        return native_write(root, &CargoVersionFile, new_version);
    }

    let mut results: Vec<UpdateResult> = Vec::new();

    // Update root manifest ([workspace.package] or [package] if present).
    if let WriteOutcome::Fallback { results: r } =
        native_write(root, &CargoVersionFile, new_version)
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
            update_member_crate(&entry, new_version, &mut results);
        }
    }

    // Update [workspace.dependencies] entries that are local path deps.
    // Re-read root content after the [workspace.package] rewrite above.
    let root_content_after = std::fs::read_to_string(&root_cargo).unwrap_or(root_content);
    let version_of = |path: &str| dependency_version(&root.join(path), Some(new_version), packages);
    if let Some(updated) = update_workspace_deps(&root_content_after, &parsed, version_of) {
        if std::fs::write(&root_cargo, &updated).is_err() {
            ui::warning(&format!("{}: failed to write", root_cargo.display()));
        } else if !results.iter().any(|result| result.path == root_cargo) {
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

    if results.is_empty() && !has_packages {
        WriteOutcome::NotDetected
    } else {
        WriteOutcome::Fallback { results }
    }
}

/// Write the new versions of `packages` into the `[workspace.dependencies]`
/// entries of the root manifest, for a bump without a new root version.
///
/// Returns the path of the manifest if it changed.
pub(crate) fn write_package_dependencies(
    root: &Path,
    packages: &PackageVersions,
) -> Option<PathBuf> {
    let manifest = root.join("Cargo.toml");
    let content = std::fs::read_to_string(&manifest).ok()?;
    let parsed: toml::Value = toml::from_str(&content).ok()?;
    let version_of = |path: &str| dependency_version(&root.join(path), None, packages);
    let updated = update_workspace_deps(&content, &parsed, version_of)?;
    if std::fs::write(&manifest, &updated).is_err() {
        ui::warning(&format!("{}: failed to write", manifest.display()));
        return None;
    }
    Some(manifest)
}

/// The version that a dependency entry for the crate in `dir` needs, or `None`
/// if the bump does not change the version of that crate.
///
/// A package that inherits its version has the root version, whatever its tag.
fn dependency_version(
    dir: &Path,
    root_version: Option<&str>,
    packages: &PackageVersions,
) -> Option<String> {
    let has_own_version = packages.contains(dir)
        && std::fs::read_to_string(dir.join("Cargo.toml"))
            .is_ok_and(|content| CargoVersionFile.read_version(&content).is_some());
    let version = if has_own_version {
        packages.new_version(dir)
    } else {
        root_version
    };
    version.map(str::to_string)
}

/// Preview the root Cargo manifest bytes produced by the workspace writer.
pub(crate) fn preview_workspace_manifest(content: &str, new_version: &str) -> Option<String> {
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
    Some(update_workspace_deps(&version_updated, &parsed, version_of).unwrap_or(version_updated))
}

/// Rewrite `version = "..."` values inside `[workspace.dependencies]` for
/// entries that declare a local `path`. `version_of` gives the version for a
/// path, or `None` to leave the entry as it is.
///
/// Returns `Some(updated_content)` if any line was changed, `None` otherwise.
/// Lines that cannot be handled (e.g. multi-line inline tables) are silently
/// skipped — they are never corrupted.
fn update_workspace_deps(
    content: &str,
    parsed: &toml::Value,
    version_of: impl Fn(&str) -> Option<String>,
) -> Option<String> {
    // Collect names and versions of local path deps from the parsed value.
    let local_deps: HashMap<String, String> = parsed
        .get("workspace")
        .and_then(|w| w.get("dependencies"))
        .and_then(|d| d.as_table())
        .map(|t| {
            t.iter()
                .filter_map(|(name, entry)| {
                    // Without a version, there is nothing to update.
                    entry.get("version")?;
                    let path = entry.get("path")?.as_str()?;
                    Some((name.clone(), version_of(path)?))
                })
                .collect()
        })
        .unwrap_or_default();

    if local_deps.is_empty() {
        return None;
    }

    let mut result = String::with_capacity(content.len());
    let mut changed = false;
    let mut in_section = false;
    let mut rewritten: std::collections::HashSet<String> = std::collections::HashSet::new();

    for line in content.lines() {
        let trimmed = line.trim();

        // Track section boundaries.
        if trimmed == "[workspace.dependencies]" {
            in_section = true;
            result.push_str(line);
            result.push('\n');
            continue;
        } else if trimmed.starts_with('[') {
            in_section = false;
        }

        if in_section {
            // Check if this line starts with a known local dep name.
            if let Some((new_line, dep_name)) = try_rewrite_dep_line(line, &local_deps) {
                result.push_str(&new_line);
                result.push('\n');
                rewritten.insert(dep_name);
                changed = true;
                continue;
            }
        }

        result.push_str(line);
        result.push('\n');
    }

    // Warn about any local path deps that were found in the parsed manifest
    // but could not be rewritten (e.g. multi-line or table-header style).
    for (dep, new_version) in &local_deps {
        if !rewritten.contains(dep) {
            ui::warning(&format!(
                "[workspace.dependencies] {dep}: version not updated \
                 — unsupported format (inline table required). \
                 Update manually: {dep} = {{ version = \"{new_version}\", path = \"...\" }}"
            ));
        }
    }

    // Preserve original trailing-newline behaviour.
    if !content.ends_with('\n') && result.ends_with('\n') {
        result.pop();
    }

    changed.then_some(result)
}

/// If `line` declares one of the `local_deps`, rewrite its inline `version =
/// "..."` value. Returns `Some((new_line, dep_name))` on success, `None` if
/// the line doesn't match or can't be handled safely (never corrupts).
fn try_rewrite_dep_line(
    line: &str,
    local_deps: &HashMap<String, String>,
) -> Option<(String, String)> {
    let trimmed = line.trim();

    // Line must look like:  dep-name = { ... }
    // Find the dep name (everything before the first `=`).
    let eq_pos = trimmed.find('=')?;
    let dep_name = trimmed[..eq_pos].trim().trim_matches('"');

    let new_version = local_deps.get(dep_name)?;

    // Only handle single-line inline tables: `dep = { version = "x", path = "y" }`.
    // If the value doesn't start with `{` or doesn't close on this line, skip.
    let value_part = trimmed[eq_pos + 1..].trim();
    if !value_part.starts_with('{') || !value_part.contains('}') {
        return None;
    }

    // Surgically replace `version = "old"` with `version = "new"` inside the
    // inline table using a simple quoted-value replacement.
    let new_value = replace_inline_version(value_part, new_version)?;

    // Reconstruct the line preserving leading whitespace.
    let leading = &line[..line.len() - line.trim_start().len()];
    let key_part = &trimmed[..eq_pos + 1]; // "dep-name ="
    Some((
        format!("{leading}{key_part} {new_value}"),
        dep_name.to_string(),
    ))
}

/// Replace `version = "..."` inside an inline TOML table string.
/// Returns `None` if the pattern is not found (nothing to do).
fn replace_inline_version(inline: &str, new_version: &str) -> Option<String> {
    // Find `version = "` followed by any chars up to the closing `"`.
    let marker = "version = \"";
    let start = inline.find(marker)?;
    let after_open = start + marker.len();
    let end_quote = inline[after_open..].find('"')?;
    let after_close = after_open + end_quote + 1; // position after closing `"`

    Some(format!(
        "{}version = \"{new_version}\"{}",
        &inline[..start],
        &inline[after_close..]
    ))
}

/// Return `true` if the manifest contains `publish = false` in its
/// `[package]` section — such crates are never published to crates.io and
/// must not have their version dragged along with the workspace.
fn is_publish_false(content: &str) -> bool {
    let mut in_package = false;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed == "[package]" {
            in_package = true;
        } else if trimmed.starts_with('[') {
            in_package = false;
        }
        if in_package && trimmed.starts_with("publish") && trimmed.contains("false") {
            return true;
        }
    }
    false
}

/// Try to update a single member crate's `Cargo.toml`.
///
/// Silently skips the file if it has no pinned `version` field (e.g. uses
/// `version.workspace = true`). Emits a warning only on I/O errors.
fn update_member_crate(path: &Path, new_version: &str, results: &mut Vec<UpdateResult>) {
    let content = match std::fs::read_to_string(path) {
        Ok(c) => c,
        Err(e) => {
            ui::warning(&format!("{}: {e}", path.display()));
            return;
        }
    };

    // Skip crates with `publish = false` — they have their own release cycle
    // and must not be dragged along with the workspace version.
    if is_publish_false(&content) {
        return;
    }

    // read_version returns None when there is no pinned version field
    // (including version.workspace = true after the toml_helpers fix).
    let old_version = match CargoVersionFile.read_version(&content) {
        Some(v) => v,
        None => return,
    };

    let updated = match CargoVersionFile.write_version(&content, new_version) {
        Ok(u) => u,
        Err(_) => return,
    };

    let new_ver = CargoVersionFile
        .read_version(&updated)
        .unwrap_or_else(|| new_version.to_string());

    if std::fs::write(path, &updated).is_err() {
        ui::warning(&format!("{}: failed to write", path.display()));
        return;
    }

    results.push(UpdateResult {
        path: path.to_path_buf(),
        name: CargoVersionFile.name().to_string(),
        old_version,
        new_version: new_ver,
        extra: None,
    });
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

    fn write_version(&self, root: &Path, new_version: &str) -> WriteOutcome {
        workspace_native_write(root, new_version, &PackageVersions::default())
    }

    fn write_root_version(
        &self,
        root: &Path,
        new_version: &str,
        packages: &PackageVersions,
    ) -> WriteOutcome {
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
