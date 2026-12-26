//! Versions in the `[workspace.dependencies]` table of a Cargo workspace.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use standard_version::{CargoVersionFile, UpdateResult, VersionFile};

use super::requirements::replace_version;
use super::{PackageVersions, VersionFileFailure, file_io};
use crate::ui;

/// Write the new versions of `packages` into the `[workspace.dependencies]`
/// entries of the root manifest, for a bump without a new root version.
///
/// Returns the path of the manifest if it changed.
pub(crate) fn write_package_dependencies(
    root: &Path,
    packages: &PackageVersions,
) -> Result<Option<PathBuf>, VersionFileFailure> {
    let manifest = root.join("Cargo.toml");
    let Ok(content) = std::fs::read_to_string(&manifest) else {
        return Ok(None);
    };
    let Ok(parsed) = toml::from_str::<toml::Value>(&content) else {
        return Ok(None);
    };
    let version_of = |path: &str| dependency_version(&root.join(path), None, None, packages, &[]);
    let Some(updated) = update_workspace_deps(&content, &parsed, version_of, true) else {
        return Ok(None);
    };
    file_io::write(&manifest, &updated)?;
    Ok(Some(manifest))
}

/// The version that a dependency entry for the crate in `dir` needs, or `None`
/// to leave the entry as it is.
///
/// `inherited_version` is the new version in `[workspace.package]`. A crate that
/// inherits its version has that one, whatever its tag. In a monorepo, a crate
/// with its own version that is not a package gets the root version only if its
/// manifest is in `written`.
pub(super) fn dependency_version(
    dir: &Path,
    root_version: Option<&str>,
    inherited_version: Option<&str>,
    packages: &PackageVersions,
    written: &[UpdateResult],
) -> Option<String> {
    let manifest = dir.join("Cargo.toml");
    let content = std::fs::read_to_string(&manifest).unwrap_or_default();
    let has_own_version = CargoVersionFile.read_version(&content).is_some();
    let is_written = || {
        let manifest = manifest.canonicalize().ok();
        written
            .iter()
            .any(|result| result.path.canonicalize().ok() == manifest)
    };
    let version = if packages.is_empty() {
        root_version
    } else if !has_own_version {
        inherited_version
    } else if packages.contains(dir) {
        packages.new_version(dir)
    } else {
        root_version.filter(|_| is_written())
    };
    version.map(str::to_string)
}

/// Rewrite `version = "..."` values inside `[workspace.dependencies]` for
/// entries that declare a local `path`. `version_of` gives the version for a
/// path, or `None` to leave the entry as it is. A requirement that
/// [`replace_version`] does not replace stays too.
///
/// Returns `Some(updated_content)` if any line was changed, `None` otherwise.
/// Lines that cannot be handled (e.g. multi-line inline tables) are silently
/// skipped — they are never corrupted. `is_reported` gives a warning for each entry
/// that must be updated by hand.
pub(super) fn update_workspace_deps(
    content: &str,
    parsed: &toml::Value,
    version_of: impl Fn(&str) -> Option<String>,
    is_reported: bool,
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
                    let requirement = entry.get("version")?.as_str()?;
                    let path = entry.get("path")?.as_str()?;
                    let updated = replace_version(requirement, &version_of(path)?)?;
                    Some((name.clone(), updated))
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
        if is_reported && !rewritten.contains(dep) {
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
