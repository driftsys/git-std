//! The packages of a monorepo and their new versions.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use standard_version::{CargoVersionFile, CustomVersionFile, RegexVersionFile, VersionFile};

/// The directory of each package, with its new version if it gets one. Also the
/// directory of each crate that has its version from a package.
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

    /// Record the crates in whose manifest the package in `dir` writes its
    /// version with one of `files`. A directory that is already recorded stays.
    pub fn insert_crates(
        &mut self,
        dir: &Path,
        files: &[CustomVersionFile],
        new_version: Option<&str>,
    ) {
        for file in files {
            let manifest = dir.join(&file.path);
            if let Some(crate_dir) = manifest.parent()
                && writes_crate_version(&manifest, file)
            {
                self.by_dir
                    .entry(canonical(crate_dir))
                    .or_insert_with(|| new_version.map(str::to_string));
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.by_dir.is_empty()
    }

    /// Whether `dir` is recorded, as a package or as a crate of a package.
    pub fn contains(&self, dir: &Path) -> bool {
        self.by_dir.contains_key(&canonical(dir))
    }

    /// The new version of the package in `dir`, or of the package that writes the
    /// version of the crate in `dir`, if it gets one.
    pub fn new_version(&self, dir: &Path) -> Option<&str> {
        self.by_dir.get(&canonical(dir))?.as_deref()
    }
}

/// Whether `file` finds the version of the crate in `manifest`, and not another
/// version, such as the one of a dependency.
fn writes_crate_version(manifest: &Path, file: &CustomVersionFile) -> bool {
    const PROBE: &str = "0.0.0-git-std-probe";
    if manifest.file_name().is_none_or(|name| name != "Cargo.toml") {
        return false;
    }
    let Ok(content) = std::fs::read_to_string(manifest) else {
        return false;
    };
    let Ok(engine) = RegexVersionFile::new(file) else {
        return false;
    };
    let updated = engine.write_version(&content, PROBE);
    let version = updated.map(|content| CargoVersionFile.read_version(&content));
    // The pattern can leave a part of the version as it is.
    version.is_ok_and(|version| version.is_some_and(|version| version.contains(PROBE)))
}

/// Make different spellings of the same directory equal.
pub(super) fn canonical(dir: &Path) -> PathBuf {
    dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf())
}
