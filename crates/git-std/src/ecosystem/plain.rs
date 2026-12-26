//! Plain VERSION file ecosystem.
//!
//! No ecosystem tooling; always uses native string manipulation.
//! No lock file to sync.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use standard_version::{CustomVersionFile, PlainVersionFile, RegexVersionFile, VersionFile};

use crate::git;

use super::members::with_following_file;
use super::packages::canonical;
use super::{
    Ecosystem, PackageVersions, SyncOutcome, VersionFileFailure, WriteOutcome, native_write,
};

const FILE: &str = "VERSION";

pub struct Plain;

/// The `VERSION` files that `custom_files` of `dir` update. Only these entries update
/// them. An entry whose pattern does not match the content does not count.
pub(super) fn configured_in(dir: &Path, custom_files: &[CustomVersionFile]) -> Vec<PathBuf> {
    let files = custom_files.iter();
    let files = files.filter(|file| file.path.file_name() == Some(OsStr::new(FILE)));
    let files = files.filter(|file| matches(&dir.join(&file.path), file));
    files
        .filter_map(|file| plain_path(&dir.join(&file.path)))
        .collect()
}

/// Whether the pattern of `file` matches the content of `path`.
pub(super) fn matches(path: &Path, file: &CustomVersionFile) -> bool {
    std::fs::read_to_string(path).is_ok_and(|content| {
        RegexVersionFile::new(file).is_ok_and(|engine| engine.detect(&content))
    })
}

/// The path of the `VERSION` file in `dir`, in one spelling.
pub(super) fn path_in(dir: &Path) -> Option<PathBuf> {
    plain_path(&dir.join(FILE))
}

/// `path` in one spelling, if it names a `VERSION` file. The file itself can be a
/// link.
fn plain_path(path: &Path) -> Option<PathBuf> {
    let is_plain = path.file_name() == Some(OsStr::new(FILE));
    is_plain.then(|| canonical(path.parent().unwrap_or(path)).join(FILE))
}

/// The directories with a `VERSION` file that the bump of `root` updates: `root`, and
/// the members of its Cargo workspace whose file follows the crate. A link to a file
/// that the same bump updates does not count.
pub(super) fn directories(
    root: &Path,
    custom_files: &[CustomVersionFile],
    packages: &PackageVersions,
) -> Vec<PathBuf> {
    let configured = configured_in(root, custom_files);
    let is_configured = |dir: &Path| {
        let path = path_in(dir);
        path.is_some_and(|path| configured.contains(&path) || packages.is_configured(&path))
    };
    let mut directories = vec![root.to_path_buf()];
    directories.extend(with_following_file(root, custom_files, packages));
    directories.retain(|dir| Plain.detect(dir) && !is_configured(dir));

    let is_link = |dir: &Path| dir.join(FILE).is_symlink();
    let plain_files = directories.iter().filter(|dir| !is_link(dir));
    let mut updated: Vec<PathBuf> = plain_files.map(|dir| canonical(&dir.join(FILE))).collect();
    let custom_files = custom_files
        .iter()
        .map(|file| (root.join(&file.path), file));
    let custom_files =
        custom_files.filter(|(path, file)| !path.is_symlink() && matches(path, file));
    updated.extend(custom_files.map(|(path, _)| canonical(&path)));
    directories.retain(|dir| !is_link(dir) || !updated.contains(&canonical(&dir.join(FILE))));
    directories
}

impl Ecosystem for Plain {
    fn name(&self) -> &'static str {
        "plain"
    }

    /// A file that Git ignores does not count, because it is not in the release.
    /// Look for the exact name: some file systems ignore the case.
    fn detect(&self, root: &Path) -> bool {
        let Ok(mut entries) = std::fs::read_dir(root) else {
            return false;
        };
        entries.any(|entry| entry.is_ok_and(|entry| entry.file_name() == FILE))
            && root.join(FILE).is_file()
            && !git::is_ignored(root, FILE)
    }

    fn version_files(&self) -> &[&str] {
        &[FILE]
    }

    fn write_version(
        &self,
        root: &Path,
        new_version: &str,
    ) -> Result<WriteOutcome, VersionFileFailure> {
        native_write(root, &PlainVersionFile, new_version)
    }

    fn sync_lock(&self, _root: &Path) -> Vec<SyncOutcome> {
        vec![SyncOutcome::NoLockFile]
    }

    fn version_file_engine(&self) -> Option<Box<dyn VersionFile>> {
        Some(Box::new(PlainVersionFile))
    }
}
