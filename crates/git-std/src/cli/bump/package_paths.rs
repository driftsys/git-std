//! Stops a bump for a package whose path has another letter case than in Git.

use std::path::Path;

use crate::config::ProjectConfig;
use crate::ecosystem::TrackedNames;

/// Check the letter case of the path of each package.
pub(super) fn check_package_paths(root: &Path, config: &ProjectConfig) -> Result<(), String> {
    if !config.monorepo {
        return Ok(());
    }
    let tracked = TrackedNames::new(root);
    for package in config.resolved_packages(root) {
        if let Some(directory) = tracked.other_case_directory(&root.join(&package.path)) {
            return Err(format!(
                "the package '{}' has the path '{}', but Git tracks the directory as \
                 '{}' (write the path as Git tracks it in the workspace list or in \
                 [[packages]], or rename the directory)",
                package.name, package.path, directory
            ));
        }
    }
    Ok(())
}
