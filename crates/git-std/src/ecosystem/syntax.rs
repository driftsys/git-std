//! The check that the TOML and JSON files in which a bump writes the version are valid.
//! The bump would release another one with its old version.

use std::path::Path;

use serde::Deserialize;
use standard_version::CustomVersionFile;
use standard_version::json::is_valid_jsonc;
use toml::Spanned;
use toml::de::{DeTable, DeValue, ValueDeserializer};

use super::members::{member_manifests, read_lossy};
use super::rust::is_private;
use super::{PackageVersions, VersionFileFailure, all_ecosystems, file_io, node, plain};
use crate::git;

/// Check the files in which the bump of `root` writes the version without an entry in
/// `version_files`: by the built-in update, npm, yarn or poetry. A file that Git ignores
/// is not in the release and does not count, unless one of `custom_files` updates it.
pub(crate) fn check_syntax(
    root: &Path,
    custom_files: &[CustomVersionFile],
    packages: &PackageVersions,
) -> Result<(), VersionFileFailure> {
    let check_file = |path: &Path| match check_file(path) {
        Err(_) if is_outside_release(root, path, custom_files) => Ok(()),
        result => result,
    };
    for eco in all_ecosystems() {
        if !eco.detect(root) {
            continue;
        }
        for name in eco.version_files() {
            check_file(&root.join(name))?;
        }
        if eco.name() == "rust" {
            let workspace = read_lossy(&root.join("Cargo.toml"));
            for path in member_manifests(root) {
                let is_package = path.parent().is_some_and(|dir| packages.contains(dir));
                if !is_package && !is_private(&read_lossy(&path), &workspace) {
                    check_file(&path)?;
                }
            }
        }
    }
    Ok(())
}

/// Whether Git ignores the file `path`, and no entry in `custom_files` updates it. The
/// release does not contain it.
fn is_outside_release(root: &Path, path: &Path, custom_files: &[CustomVersionFile]) -> bool {
    let is_updated = custom_files
        .iter()
        .any(|file| root.join(&file.path) == path && plain::matches(path, file));
    !is_updated && is_ignored(path)
}

/// Whether Git ignores the file `path`. A tracked file is never ignored.
pub(super) fn is_ignored(path: &Path) -> bool {
    let name = path.file_name().and_then(|name| name.to_str());
    path.parent()
        .zip(name)
        .is_some_and(|(dir, name)| git::is_ignored(dir, name))
}

/// Check that the version file `path` is valid, if it exists.
pub(super) fn check_file(path: &Path) -> Result<(), VersionFileFailure> {
    if !path.exists() {
        return Ok(());
    }
    let is_toml = path
        .extension()
        .is_some_and(|extension| extension == "toml");
    let is_jsonc = ["deno.json", "deno.jsonc", "project.json"]
        .iter()
        .any(|name| path.ends_with(name));
    let is_package_json = path.ends_with("package.json");
    let is_invalid = |content: &str| {
        is_toml && !is_valid_toml(content)
            || is_jsonc && !is_valid_jsonc(content)
            || is_package_json && node::is_invalid(content)
    };
    let Some(content) = file_io::read_if(path, is_invalid)? else {
        return Ok(());
    };
    if !is_invalid(&content) {
        return Ok(());
    }
    let format = if is_toml { "TOML" } else { "JSON" };
    let advice = if is_package_json && is_valid_jsonc(&content) {
        ": remove comments, trailing commas and other extensions of JSON, also if the package \
         manager accepts them"
    } else {
        ""
    };
    let cause = format!("it is not a valid {format} file{advice}");
    Err(VersionFileFailure::other(path.to_path_buf(), &cause))
}

/// The parts of `content` that the TOML parser can read: all of a valid file. A value
/// that is not valid, such as `1.75.0` without quotes, becomes a string with its text.
pub(super) fn readable_toml(content: &str) -> toml::Table {
    let (table, _) = DeTable::parse_recoverable(content);
    readable_table(table.into_inner(), content)
}

fn readable_table(table: DeTable<'_>, content: &str) -> toml::Table {
    let entries = table.into_iter().map(|(key, value)| {
        let span = value.span();
        let value = match value.into_inner() {
            DeValue::Table(table) => toml::Value::Table(readable_table(table, content)),
            value => {
                let value = ValueDeserializer::from(Spanned::new(span.clone(), value));
                toml::Value::deserialize(value)
                    .unwrap_or_else(|_| toml::Value::String(content[span].to_string()))
            }
        };
        (key.into_inner().into_owned(), value)
    });
    entries.collect()
}

fn is_valid_toml(content: &str) -> bool {
    DeTable::parse(content).is_ok()
}
