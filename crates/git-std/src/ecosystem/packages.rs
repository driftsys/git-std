//! The packages of a monorepo and their new versions.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use standard_version::{CargoVersionFile, CustomVersionFile, RegexVersionFile, VersionFile};

use super::plain;

/// The directory of each package, with its new version if it gets one. Also the
/// directory of each crate that has its version from a package.
///
/// Has no directories outside monorepo mode, where no member of a workspace has its own
/// tag, nor for a bump that writes one version into all files (`bump --stable`). Then
/// [`RootManifest`](super::RootManifest) also writes a second version of the root.
#[derive(Default)]
pub struct PackageVersions {
    by_dir: HashMap<PathBuf, Option<String>>,
    /// The `VERSION` files with an entry of the root or of a package.
    configured: HashSet<PathBuf>,
}

impl PackageVersions {
    /// Record the package in `dir`. `new_version` is `None` if the bump does
    /// not change its version.
    pub fn insert(&mut self, dir: &Path, new_version: Option<&str>) {
        self.by_dir
            .insert(canonical(dir), new_version.map(str::to_string));
    }

    /// Record the `VERSION` files that `files` of the root or a package in `dir` list.
    pub fn insert_configured(&mut self, dir: &Path, files: &[CustomVersionFile]) {
        self.configured.extend(plain::configured_in(dir, files));
    }

    pub(super) fn is_configured(&self, file: &Path) -> bool {
        self.configured.contains(file)
    }

    /// Whether only an entry in the configuration updates the `VERSION` file in `dir`.
    pub fn has_configured_plain_file(&self, dir: &Path) -> bool {
        plain::path_in(dir).is_some_and(|path| self.is_configured(&path))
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
