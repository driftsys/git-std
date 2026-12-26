//! Project manifest ecosystem.
//!
//! Supports `project.toml`, `project.json`, and `project.yaml` — the
//! driftsys project manifest format. No ecosystem tooling; always uses
//! native string manipulation. No lock file to sync.

use std::path::Path;

use standard_version::{
    ProjectJsonVersionFile, ProjectTomlVersionFile, ProjectYamlVersionFile, VersionFile,
};

use super::{Ecosystem, SyncOutcome, VersionFileFailure, WriteOutcome, native_write};

pub struct Project;

impl Ecosystem for Project {
    fn name(&self) -> &'static str {
        "project"
    }

    fn detect(&self, root: &Path) -> bool {
        root.join("project.toml").exists()
            || root.join("project.json").exists()
            || root.join("project.yaml").exists()
    }

    fn version_files(&self) -> &[&str] {
        &["project.toml", "project.json", "project.yaml"]
    }

    fn write_version(
        &self,
        root: &Path,
        new_version: &str,
    ) -> Result<WriteOutcome, VersionFileFailure> {
        let engines: [&dyn VersionFile; 3] = [
            &ProjectTomlVersionFile,
            &ProjectJsonVersionFile,
            &ProjectYamlVersionFile,
        ];
        let mut all_results = Vec::new();
        for engine in engines {
            if let WriteOutcome::Fallback { results } = native_write(root, engine, new_version)? {
                all_results.extend(results);
            }
        }
        Ok(if all_results.is_empty() {
            WriteOutcome::NotDetected
        } else {
            WriteOutcome::Fallback {
                results: all_results,
            }
        })
    }

    fn sync_lock(&self, _root: &Path) -> Vec<SyncOutcome> {
        vec![SyncOutcome::NoLockFile]
    }

    fn version_file_engines(&self) -> Vec<Box<dyn VersionFile>> {
        vec![
            Box::new(ProjectTomlVersionFile),
            Box::new(ProjectJsonVersionFile),
            Box::new(ProjectYamlVersionFile),
        ]
    }
}
