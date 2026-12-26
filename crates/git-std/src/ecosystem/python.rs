//! Python ecosystem — uv / poetry.
//!
//! Package manager is auto-detected via lock file presence.

use std::path::{Path, PathBuf};

use standard_version::{PyprojectVersionFile, VersionFile};

use super::{
    Ecosystem, SyncOutcome, VersionFileFailure, WriteOutcome, cmd, native_write, try_sync,
};
use crate::ui;

pub struct Python;

/// Detected Python package manager.
enum Pm {
    Uv,
    Poetry,
    Unknown,
}

fn detect_pm(root: &Path) -> Pm {
    if root.join("uv.lock").exists() {
        Pm::Uv
    } else if root.join("poetry.lock").exists() {
        Pm::Poetry
    } else {
        Pm::Unknown
    }
}

impl Ecosystem for Python {
    fn name(&self) -> &'static str {
        "python"
    }

    fn detect(&self, root: &Path) -> bool {
        root.join("pyproject.toml").exists()
    }

    fn version_files(&self) -> &[&str] {
        &["pyproject.toml"]
    }

    fn write_version(
        &self,
        root: &Path,
        new_version: &str,
    ) -> Result<WriteOutcome, VersionFileFailure> {
        match detect_pm(root) {
            Pm::Poetry => try_poetry_version(root, new_version),
            _ => native_write(root, &PyprojectVersionFile, new_version),
        }
    }

    fn sync_lock(&self, root: &Path) -> Vec<SyncOutcome> {
        match detect_pm(root) {
            Pm::Uv => vec![try_sync(root, "uv.lock", "uv", &["lock"])],
            Pm::Poetry => vec![try_sync(
                root,
                "poetry.lock",
                "poetry",
                &["lock", "--no-update"],
            )],
            Pm::Unknown => vec![SyncOutcome::NoLockFile],
        }
    }

    fn lock_files(&self, root: &Path) -> Vec<&'static str> {
        match detect_pm(root) {
            Pm::Uv => vec!["uv.lock"],
            Pm::Poetry => vec!["poetry.lock"],
            Pm::Unknown => Vec::new(),
        }
    }

    fn version_file_engine(&self) -> Option<Box<dyn VersionFile>> {
        Some(Box::new(PyprojectVersionFile))
    }
}

fn try_poetry_version(root: &Path, new_version: &str) -> Result<WriteOutcome, VersionFileFailure> {
    match cmd::run_tool(root, "poetry", &["version", new_version]) {
        Ok(status) if status.success() => Ok(WriteOutcome::CliModified {
            files: vec![root.join("pyproject.toml")],
        }),
        _ => {
            ui::warning("poetry version not available \u{2014} using built-in version update");
            native_write(root, &PyprojectVersionFile, new_version)
        }
    }
}

/// Fail if the version of a Poetry project is not in `written`, the files that
/// the bump changed. The built-in update knows only a `version` line below the
/// header of a table, and not each TOML notation.
///
/// Without a `poetry.lock`, only the `tool.poetry` table shows that a project
/// uses Poetry.
pub(super) fn check_poetry_version(
    root: &Path,
    written: &[PathBuf],
) -> Result<(), VersionFileFailure> {
    let path = root.join("pyproject.toml");
    if !path.exists() || written.contains(&path) {
        return Ok(());
    }
    let content = std::fs::read_to_string(&path).ok();
    let manifest = content.and_then(|content| content.parse::<toml::Table>().ok());
    let is_stale = match &manifest {
        Some(manifest) => {
            let poetry = manifest.get("tool").and_then(|tool| tool.get("poetry"));
            let mut tables = [manifest.get("project"), poetry].into_iter().flatten();
            let has_version = tables.any(|table| table.get("version").is_some());
            has_version && (poetry.is_some() || root.join("poetry.lock").exists())
        }
        None => root.join("poetry.lock").exists(),
    };
    if is_stale {
        let cause = if manifest.is_some() {
            "the built-in update needs the version as `version = \"...\"` on a line \
             below the header of its table"
        } else {
            "it is not a valid TOML file"
        };
        return Err(VersionFileFailure::other(path, cause));
    }
    Ok(())
}
