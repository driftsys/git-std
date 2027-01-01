//! Versions in `package.json` files that another program may change during the bump.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use standard_version::{JsonVersionFile, VersionFile};

use super::{BumpResult, VersionFileFailure, file_io, node, packages::canonical};

/// The version that each `package.json` must keep until the hooks run.
#[derive(Default)]
pub(crate) struct ManifestVersions {
    versions: BTreeMap<PathBuf, String>,
}

impl ManifestVersions {
    /// Record the version that the `package.json` in `dir` has now.
    pub(crate) fn record(&mut self, dir: &Path) {
        self.record_file(&dir.join("package.json"));
    }

    fn record_file(&mut self, path: &Path) {
        // A link and its target are one file with one record.
        let path = canonical(path);
        let version = std::fs::read_to_string(&path)
            .ok()
            .and_then(|content| JsonVersionFile.read_version(&content));
        if let Some(version) = version {
            self.versions.insert(path, version);
        } else {
            self.versions.remove(&path);
        }
    }

    /// Record the version that the package manager wrote in `dir`, and restore the others. An
    /// entry of `version_files` that changes another field then finds the correct version.
    pub(super) fn record_only(&mut self, dir: &Path) -> Result<(), VersionFileFailure> {
        self.record(dir);
        self.restore()
    }

    /// Record again each `package.json` that the bump wrote.
    pub(crate) fn record_written(&mut self, written: &BumpResult) {
        let updated = written.update_results.iter().map(|result| &result.path);
        for path in updated.chain(&written.modified_paths) {
            // An entry can name the target of a link, which can have another name.
            if path.ends_with("package.json") || self.versions.contains_key(&canonical(path)) {
                self.record_file(path);
            }
        }
    }

    /// Write the recorded version again into each file that has another one.
    pub(crate) fn restore(&self) -> Result<(), VersionFileFailure> {
        for (path, recorded) in &self.versions {
            let content = file_io::read(path)?;
            let found = JsonVersionFile.read_version(&content);
            if found.as_ref() == Some(recorded) {
                continue;
            }
            let updated = JsonVersionFile
                .write_version(&content, recorded)
                .map_err(|_| {
                    VersionFileFailure::other(
                        path.clone(),
                        "it has no version that the built-in update can replace",
                    )
                })?;
            file_io::write(path, &updated)?;
            let dir = path.parent().unwrap_or(path);
            // The target of a link can have another name.
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            crate::ui::warning(&format!(
                "{}: another program changed the version to {} — the bump wrote {recorded} again",
                node::repository_path(dir, &name),
                found.as_deref().unwrap_or("none")
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restore_keeps_recorded_version_and_unchanged_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("package.json");
        let original = "{ \"version\": \"1.0.0\" }\n";
        std::fs::write(&path, original).unwrap();
        let mut versions = ManifestVersions::default();
        versions.record(dir.path());
        versions.restore().unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
        std::fs::write(&path, original.replace("1.0.0", "2.0.0")).unwrap();
        versions.restore().unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
    }

    #[test]
    fn record_written_replaces_record() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("package.json");
        let original = "{\"version\":\"1.0.0\"}";
        std::fs::write(&path, original).unwrap();
        let mut versions = ManifestVersions::default();
        versions.record(dir.path());
        std::fs::write(&path, original.replace("1.0.0", "2.0.0")).unwrap();
        versions.record_written(&BumpResult {
            update_results: Vec::new(),
            modified_paths: vec![path.clone()],
            lock_ecosystems: Vec::new(),
        });
        std::fs::write(&path, original).unwrap();
        versions.restore().unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            original.replace("1.0.0", "2.0.0")
        );
    }

    #[test]
    fn manifest_without_version_is_not_recorded() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("package.json");
        std::fs::write(&path, "{}").unwrap();
        let mut versions = ManifestVersions::default();
        versions.record(dir.path());
        assert!(versions.versions.is_empty());
        versions.restore().unwrap();
        // A file that has no version now loses its record.
        std::fs::write(&path, "{\"version\":\"1.0.0\"}").unwrap();
        versions.record(dir.path());
        std::fs::write(&path, "{}").unwrap();
        versions.record(dir.path());
        assert!(versions.versions.is_empty());
    }
}
