//! The packages of a monorepo and their new versions.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// The directory of each package, with its new version if it gets one.
///
/// Empty outside monorepo mode, where no member of a workspace has its own tag.
#[derive(Default)]
pub struct PackageVersions {
    by_dir: HashMap<PathBuf, Option<String>>,
}

impl PackageVersions {
    /// Record the package in `dir`. `new_version` is `None` if the bump does
    /// not change its version.
    pub fn insert(&mut self, dir: &Path, new_version: Option<&str>) {
        self.by_dir
            .insert(canonical(dir), new_version.map(str::to_string));
    }

    pub fn is_empty(&self) -> bool {
        self.by_dir.is_empty()
    }

    /// Whether the directory `dir` is a package.
    pub fn contains(&self, dir: &Path) -> bool {
        self.by_dir.contains_key(&canonical(dir))
    }

    /// The new version of the package in `dir`, if it gets one.
    pub fn new_version(&self, dir: &Path) -> Option<&str> {
        self.by_dir.get(&canonical(dir))?.as_deref()
    }
}

/// Make different spellings of the same directory equal.
pub(super) fn canonical(dir: &Path) -> PathBuf {
    dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf())
}
