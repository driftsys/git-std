//! Packages of a monorepo that have their own version.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// The directory of each package, with its new version if it gets one.
///
/// Empty outside monorepo mode, where the bump gives all workspace members the
/// same version.
#[derive(Default)]
pub struct PackageVersions {
    by_dir: HashMap<PathBuf, Option<String>>,
}

impl PackageVersions {
    /// Record the package in `dir`. `new_version` is `None` if the bump does
    /// not change its version.
    pub fn insert(&mut self, dir: &Path, new_version: Option<&str>) {
        self.by_dir
            .insert(dir.to_path_buf(), new_version.map(str::to_string));
    }

    /// Whether the directory `dir` is a package.
    pub fn contains(&self, dir: &Path) -> bool {
        self.by_dir.contains_key(dir)
    }

    /// The new version of the package in `dir`, if it gets one.
    pub fn new_version(&self, dir: &Path) -> Option<&str> {
        self.by_dir.get(dir)?.as_deref()
    }
}
