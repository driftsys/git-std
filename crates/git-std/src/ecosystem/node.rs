//! Node ecosystem — npm / yarn / pnpm.
//!
//! The nearest lock file decides which package manager is used.

use std::path::{Path, PathBuf};

use standard_version::json::{is_valid_json, is_valid_jsonc, json_field_text};
use standard_version::{DenoVersionFile, JsonVersionFile, VersionFile};

use super::lock_sync::with_slashes;
use super::members::read_lossy;
use super::packages::canonical;
use super::syntax::check_file;
use super::{
    Ecosystem, SyncOutcome, VersionFileFailure, WriteOutcome, cmd, native_write, try_sync,
};
use crate::{git, ui};

pub struct Node;

/// Detected Node package manager.
#[derive(Clone, Copy)]
enum Pm {
    Npm,
    Yarn,
    Pnpm,
}

const LOCK_FILES: [(&str, Pm); 3] = [
    ("pnpm-lock.yaml", Pm::Pnpm),
    ("yarn.lock", Pm::Yarn),
    ("package-lock.json", Pm::Npm),
];

fn lock_file_in(dir: &Path) -> Option<(&'static str, Pm)> {
    let mut files = LOCK_FILES.into_iter();
    files.find(|(file, _)| dir.join(file).exists())
}

/// Whether `dir` has a `package.json` without a version.
pub(super) fn has_manifest_without_version(dir: &Path) -> bool {
    dir.join("package.json").is_file() && has_no_version(&read_lossy(&dir.join("package.json")))
}

/// Whether the `package.json` with `content` has no version. This can also be known for
/// one that is not valid, for example because it has a comment.
fn has_no_version(content: &str) -> bool {
    if is_valid_json(content) {
        JsonVersionFile.read_version(content).is_none()
    } else {
        is_valid_jsonc(content) && DenoVersionFile.read_version(content).is_none()
    }
}

/// Whether the bump must not write the `package.json` with `content`: it is not strict
/// JSON, and can have a version.
pub(super) fn is_invalid(content: &str) -> bool {
    !is_valid_json(content) && !has_no_version(content)
}

/// Whether `dir` has the lock file of a Node package manager.
pub(super) fn has_lock_file(dir: &Path) -> bool {
    lock_file_in(dir).is_some()
}

/// The canonical path of `root`, and of the root of its repository.
fn with_repository(root: &Path) -> (PathBuf, PathBuf) {
    let root = canonical(root);
    let top = git::workdir(&root).map_or_else(|_| root.clone(), |top| canonical(&top));
    (root, top)
}

/// The path of `file` in `root`, relative to the root of the repository, with `/`.
pub(super) fn repository_path(root: &Path, file: &str) -> String {
    let (directory, top) = with_repository(root);
    let path = directory.join(file);
    with_slashes(path.strip_prefix(top).unwrap_or(&path))
}

/// The package manager of the nearest lock file, in `root` or above it in the
/// repository. The lock file of a workspace is in the root of the workspace.
fn detect_pm(root: &Path) -> Pm {
    let (root, top) = with_repository(root);
    let mut directories = root.ancestors().take_while(|dir| dir.starts_with(&top));
    let lock_file = directories.find_map(lock_file_in);
    lock_file.map_or(Pm::Npm, |(_, manager)| manager)
}

/// Whether a `package.json` above `root` in the repository has the field `workspaces`.
fn is_below_workspace(root: &Path) -> bool {
    let (root, top) = with_repository(root);
    let directories = root.ancestors().take_while(|dir| dir.starts_with(&top));
    directories.skip(1).any(has_workspaces)
}

/// Whether the `package.json` in `dir` has the field `workspaces`.
fn has_workspaces(dir: &Path) -> bool {
    let manifest = read_lossy(&dir.join("package.json"));
    json_field_text(&manifest, "workspaces").is_ok_and(|field| field.is_some())
}

impl Ecosystem for Node {
    fn name(&self) -> &'static str {
        "node"
    }

    fn detect(&self, root: &Path) -> bool {
        root.join("package.json").exists()
    }

    fn version_files(&self) -> &[&str] {
        &["package.json"]
    }

    fn write_version(
        &self,
        root: &Path,
        new_version: &str,
    ) -> Result<WriteOutcome, VersionFileFailure> {
        // npm and yarn would add a version to a manifest without one.
        if has_manifest_without_version(root) {
            return Ok(WriteOutcome::NotDetected);
        }
        match detect_pm(root) {
            Pm::Npm if !is_kept_by_npm(new_version) => {
                let cause = format!("npm cannot write {new_version}");
                let advice = if has_version_scripts(root) {
                    ", the version scripts do not run"
                } else {
                    ""
                };
                write_without(root, &cause, advice, new_version)
            }
            Pm::Npm => {
                // Settings can make npm write the root or the members too.
                let mut args = vec![
                    "version",
                    new_version,
                    "--no-git-tag-version",
                    "--no-include-workspace-root",
                ];
                // In a member, npm would with this option not read the settings of the root.
                if !is_below_workspace(root) {
                    args.push("--no-workspaces");
                }
                write_with(root, "npm", &args, new_version)
            }
            Pm::Yarn => {
                let args = [
                    "version",
                    "--new-version",
                    new_version,
                    "--no-git-tag-version",
                ];
                write_with(root, "yarn", &args, new_version)
            }
            Pm::Pnpm => {
                // `pnpm version` runs npm before pnpm 11, and can refuse a changed work tree.
                native_write(root, &JsonVersionFile, new_version)
            }
        }
    }

    fn sync_lock(&self, root: &Path) -> Vec<SyncOutcome> {
        match detect_pm(root) {
            Pm::Npm => {
                // With the setting `save=false`, npm would not write the file.
                let mut args = vec!["install", "--package-lock-only", "--save"];
                // With the setting `workspaces=true`, npm would fail outside of a workspace.
                if !has_workspaces(root) && !is_below_workspace(root) {
                    args.push("--no-workspaces");
                }
                vec![try_sync(root, "package-lock.json", "npm", &args)]
            }
            Pm::Yarn => vec![try_sync(
                root,
                "yarn.lock",
                "yarn",
                &["install", "--mode", "update-lockfile"],
            )],
            Pm::Pnpm => vec![try_sync(
                root,
                "pnpm-lock.yaml",
                "pnpm",
                &["install", "--lockfile-only"],
            )],
        }
    }

    fn lock_files(&self, root: &Path) -> Vec<&'static str> {
        let lock_file = lock_file_in(root);
        lock_file.map(|(file, _)| file).into_iter().collect()
    }

    fn version_file_engine(&self) -> Option<Box<dyn VersionFile>> {
        Some(Box::new(JsonVersionFile))
    }
}

/// Whether npm writes `version` as it is. It changes `2027.01.0` to `2027.1.0`, and
/// removes build metadata. The scripts of the package would get the changed version too.
fn is_kept_by_npm(version: &str) -> bool {
    semver::Version::parse(version).is_ok_and(|version| version.build.is_empty())
}

/// Whether the `package.json` in `dir` has scripts that `npm version` would run.
fn has_version_scripts(dir: &Path) -> bool {
    let manifest = read_lossy(&dir.join("package.json"));
    let scripts = json_field_text(&manifest, "scripts").ok().flatten();
    scripts.is_some_and(|scripts| {
        ["preversion", "version", "postversion"]
            .iter()
            .any(|name| json_field_text(scripts, name).is_ok_and(|script| script.is_some()))
    })
}

/// The version in the `package.json` in `dir`.
fn version_in(dir: &Path) -> Option<String> {
    let content = std::fs::read_to_string(dir.join("package.json")).ok()?;
    JsonVersionFile.read_version(&content)
}

/// Write the version with the package manager `tool`. It can end without an error and
/// not write `new_version`, for example because of a `version` script. Then the
/// built-in update writes it.
fn write_with(
    root: &Path,
    tool: &str,
    args: &[&str],
    new_version: &str,
) -> Result<WriteOutcome, VersionFileFailure> {
    // A file that Git ignores can be without a version that can be read.
    let had_version = version_in(root).is_some();
    let cause = match cmd::run_tool(root, tool, args) {
        Ok(status) if status.success() => {
            if version_in(root).as_deref() == Some(new_version) {
                return Ok(WriteOutcome::CliModified {
                    files: vec![root.join("package.json")],
                });
            }
            format!("did not write {new_version}")
        }
        Ok(_) => "failed".to_string(),
        Err(_) => "not available".to_string(),
    };
    let outcome = write_without(root, &format!("{tool} version {cause}"), "", new_version)?;
    if had_version && version_in(root).as_deref() != Some(new_version) {
        let path = root.join("package.json");
        check_file(&path)?;
        let cause = "it has no version that the built-in update can replace";
        return Err(VersionFileFailure::other(path, cause));
    }
    Ok(outcome)
}

/// Write the version with the built-in update, because of `cause`. The warning ends with
/// `advice`.
fn write_without(
    root: &Path,
    cause: &str,
    advice: &str,
    new_version: &str,
) -> Result<WriteOutcome, VersionFileFailure> {
    let path = repository_path(root, "package.json");
    ui::warning(&format!(
        "{path}: {cause} \u{2014} using built-in version update{advice}"
    ));
    native_write(root, &JsonVersionFile, new_version)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_without_version_in_non_utf8() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("package.json");
        assert!(!has_manifest_without_version(dir.path()));
        std::fs::write(&path, b"{\"name\":\"caf\xe9\"}").unwrap();
        assert!(has_manifest_without_version(dir.path()));
        std::fs::write(&path, b"{\"name\":\"caf\xe9\",\"version\":\"1.0.0\"}").unwrap();
        assert!(!has_manifest_without_version(dir.path()));
    }
}
