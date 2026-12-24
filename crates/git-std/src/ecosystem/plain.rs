//! Plain VERSION file ecosystem.
//!
//! No ecosystem tooling; always uses native string manipulation.
//! No lock file to sync.

use std::ffi::OsStr;
use std::path::{Component, Path};

use standard_version::{CustomVersionFile, PlainVersionFile, VersionFile};

use crate::git;

use super::{Ecosystem, SyncOutcome, VersionFileFailure, WriteOutcome, native_write};

const FILE: &str = "VERSION";

pub struct Plain;

/// Whether `custom_files` has an entry for the file. Then only this entry
/// updates it.
pub(crate) fn is_configured(custom_files: &[CustomVersionFile]) -> bool {
    custom_files.iter().any(|file| {
        let parts = Path::new(&file.path).components();
        parts
            .filter(|part| *part != Component::CurDir)
            .eq([Component::Normal(OsStr::new(FILE))])
    })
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
