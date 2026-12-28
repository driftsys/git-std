//! Python ecosystem — uv / poetry.
//!
//! Package manager is auto-detected via lock file presence.

use std::path::{Path, PathBuf};

use standard_version::{PyprojectVersionFile, VersionFile};

use super::node::repository_path;
use super::syntax::{check_file, is_ignored};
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
                poetry_lock_args(root),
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

/// The version in the `pyproject.toml` in `dir`.
fn version_in(dir: &Path) -> Option<String> {
    let content = std::fs::read_to_string(dir.join("pyproject.toml")).ok()?;
    PyprojectVersionFile.read_version(&content)
}

/// Write the version with `poetry version`. It can end without an error and not write
/// `new_version`: Poetry 2.3 and later writes `1.1.0rc0` for `1.1.0-rc.0`. Then the
/// built-in update writes it. If the file then does not have `new_version`, for example
/// because the command removed the version, this is an error.
///
/// For a file without a version, the command is not run, and the file is not written. Its
/// lock file is still synced.
fn try_poetry_version(root: &Path, new_version: &str) -> Result<WriteOutcome, VersionFileFailure> {
    // Poetry can also manage only the dependencies of a project without a version. Poetry 1
    // would add a version to such a project.
    if version_in(root).is_none() {
        return Ok(
            match native_write(root, &PyprojectVersionFile, new_version)? {
                WriteOutcome::NotDetected => WriteOutcome::Fallback {
                    results: Vec::new(),
                },
                outcome => outcome,
            },
        );
    }
    match cmd::run_tool(root, "poetry", &["version", new_version]) {
        Ok(status) if status.success() => {
            if version_in(root).as_deref() == Some(new_version) {
                let files = vec![root.join("pyproject.toml")];
                return Ok(WriteOutcome::CliModified { files });
            }
            let path = repository_path(root, "pyproject.toml");
            ui::warning(&format!(
                "{path}: poetry version did not write {new_version} \u{2014} using built-in version update"
            ));
        }
        _ => ui::warning("poetry version not available \u{2014} using built-in version update"),
    }
    let outcome = native_write(root, &PyprojectVersionFile, new_version)?;
    if version_in(root).as_deref() != Some(new_version) {
        let path = root.join("pyproject.toml");
        check_file(&path)?;
        let cause = "it has no version that the built-in update can replace";
        return Err(VersionFileFailure::other(path, cause));
    }
    Ok(outcome)
}

/// The arguments that sync `poetry.lock` in `root` and do not update the dependencies.
/// Poetry 2 has no option `--no-update`. Without it, Poetry 1 updates all of them. So
/// only a version 2 or later that can be read is without the option. A `poetry` that
/// cannot be started gets it too, for the hint of the warning. The question asks for an
/// answer without colour: with colour, the answer does not start with `Poetry`.
fn poetry_lock_args(root: &Path) -> &'static [&'static str] {
    let question = ["--version", "--no-ansi"];
    let output = cmd::tool_output(root, "poetry", &question).unwrap_or_default();
    match poetry_major(&output) {
        Some(major) if major >= 2 => &["lock"],
        _ => &["lock", "--no-update"],
    }
}

/// The major version in the output of `poetry --version`, which must start with
/// `Poetry (version ` or with the older text `Poetry version `: `Poetry (version 2.5.3)`
/// gives 2.
fn poetry_major(output: &str) -> Option<u64> {
    let version = output
        .strip_prefix("Poetry (version ")
        .or_else(|| output.strip_prefix("Poetry version "))?;
    let end = version.find(|c: char| !c.is_ascii_digit());
    version[..end.unwrap_or(version.len())].parse().ok()
}

/// Fail if the version of a Poetry project is not in `written`, the files that
/// the bump changed. The built-in update knows only a version that is a string.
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
        None => root.join("poetry.lock").exists() && !is_ignored(&path),
    };
    if is_stale {
        let cause = if manifest.is_some() {
            "the built-in update needs a version that is a string"
        } else {
            "it is not a valid TOML file"
        };
        return Err(VersionFileFailure::other(path, cause));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::poetry_major;

    #[test]
    fn the_major_version_is_read_from_each_form_of_the_output() {
        assert_eq!(poetry_major("Poetry (version 2.5.3)\n"), Some(2));
        assert_eq!(poetry_major("Poetry (version 1.8.5)\n"), Some(1));
        assert_eq!(poetry_major("Poetry (version 10.0.0)\n"), Some(10));
        assert_eq!(poetry_major("Poetry version 1.1.13\n"), Some(1));
        assert_eq!(poetry_major(""), None);
        assert_eq!(poetry_major("Poetry (version 2.0.0.dev0)\n"), Some(2));
        let other = "Python version 3.12 found\nPoetry (version 1.8.5)\n";
        assert_eq!(poetry_major(other), None);
        assert_eq!(
            poetry_major("\u{1b}[36mPoetry\u{1b}[39m (version 2.5.3)\n"),
            None
        );
    }
}
