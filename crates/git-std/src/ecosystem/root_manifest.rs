//! The `Cargo.toml` in the directory that a bump writes.

use standard_version::cargo::{write_package_version, write_workspace_package_version};
use standard_version::{CargoVersionFile, VersionFile, VersionFileError};

use super::PackageVersions;
use super::rust::package_field;

/// [`CargoVersionFile`], which also gives a second version the new one.
///
/// Outside monorepo mode, a manifest with `[package].version` and
/// `[workspace.package].version` gets the new version in both, if the version that
/// is read is also `[package].version`. It is still the first one that is read.
pub(crate) struct RootManifest {
    has_one_version: bool,
}

impl RootManifest {
    /// `packages` is empty for a bump that writes one version into all files.
    pub(crate) fn new(packages: &PackageVersions) -> Self {
        Self {
            has_one_version: packages.is_empty(),
        }
    }
}

impl VersionFile for RootManifest {
    fn name(&self) -> &str {
        CargoVersionFile.name()
    }

    fn filenames(&self) -> &[&str] {
        CargoVersionFile.filenames()
    }

    fn detect(&self, content: &str) -> bool {
        CargoVersionFile.detect(content)
    }

    fn read_version(&self, content: &str) -> Option<String> {
        CargoVersionFile.read_version(content)
    }

    fn write_version(&self, content: &str, new_version: &str) -> Result<String, VersionFileError> {
        // The line scanner that reads the version does not find a header with a
        // comment. Then it can read `[workspace.package]` for `[package]`.
        let read = CargoVersionFile.read_version(content);
        let own = package_field(content, "version");
        let is_same = read.is_some() && read.as_deref() == own.as_ref().and_then(|v| v.as_str());
        if self.has_one_version
            && is_same
            && let Ok(updated) = write_package_version(content, new_version)
            && let Ok(updated) = write_workspace_package_version(&updated, new_version)
        {
            return Ok(updated);
        }
        CargoVersionFile.write_version(content, new_version)
    }
}
