//! Node ecosystem — npm / yarn / pnpm.
//!
//! The nearest lock file decides which package manager is used.

use std::path::Path;

use standard_version::{JsonVersionFile, VersionFile};

use super::packages::canonical;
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

/// Whether `dir` has a `package.json` without a version. One that git-std cannot parse
/// does not count, because npm and yarn can: it can start with a byte order mark.
pub(super) fn has_manifest_without_version(dir: &Path) -> bool {
    std::fs::read_to_string(dir.join("package.json")).is_ok_and(|content| {
        let is_json = serde_json::from_str::<serde_json::Value>(&content).is_ok();
        is_json && JsonVersionFile.read_version(&content).is_none()
    })
}

/// Whether `dir` has the lock file of a Node package manager.
pub(super) fn has_lock_file(dir: &Path) -> bool {
    lock_file_in(dir).is_some()
}

/// The package manager of the nearest lock file, in `root` or above it in the
/// repository. The lock file of a workspace is in the root of the workspace.
fn detect_pm(root: &Path) -> Pm {
    let root = canonical(root);
    let top = git::workdir(&root).map_or_else(|_| root.clone(), |top| canonical(&top));
    let mut directories = root.ancestors().take_while(|dir| dir.starts_with(&top));
    let lock_file = directories.find_map(lock_file_in);
    lock_file.map_or(Pm::Npm, |(_, manager)| manager)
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
            Pm::Npm => try_npm_version(root, new_version),
            Pm::Yarn => try_yarn_version(root, new_version),
            Pm::Pnpm => {
                // `pnpm version` runs npm before pnpm 11, and can refuse a changed work tree.
                native_write(root, &JsonVersionFile, new_version)
            }
        }
    }

    fn sync_lock(&self, root: &Path) -> Vec<SyncOutcome> {
        match detect_pm(root) {
            Pm::Npm => vec![try_sync(
                root,
                "package-lock.json",
                "npm",
                &["install", "--package-lock-only"],
            )],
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

fn try_npm_version(root: &Path, new_version: &str) -> Result<WriteOutcome, VersionFileFailure> {
    match cmd::run_tool(
        root,
        "npm",
        &["version", new_version, "--no-git-tag-version"],
    ) {
        Ok(status) if status.success() => Ok(WriteOutcome::CliModified {
            files: vec![root.join("package.json")],
        }),
        _ => {
            ui::warning("npm version not available \u{2014} using built-in version update");
            native_write(root, &JsonVersionFile, new_version)
        }
    }
}

fn try_yarn_version(root: &Path, new_version: &str) -> Result<WriteOutcome, VersionFileFailure> {
    match cmd::run_tool(
        root,
        "yarn",
        &[
            "version",
            "--new-version",
            new_version,
            "--no-git-tag-version",
        ],
    ) {
        Ok(status) if status.success() => Ok(WriteOutcome::CliModified {
            files: vec![root.join("package.json")],
        }),
        _ => {
            ui::warning("yarn version not available \u{2014} using built-in version update");
            native_write(root, &JsonVersionFile, new_version)
        }
    }
}
