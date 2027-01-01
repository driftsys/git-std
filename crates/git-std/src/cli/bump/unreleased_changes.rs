//! Tracked files that another program changed during the bump.

use std::path::Path;

use crate::{git, ui};

/// Stage `paths`, and each tracked npm lock file that changed: `npm version` writes the new
/// version into it, also if its sync fails. If Git cannot list the changes, only `paths` are
/// staged.
pub(super) fn stage(workdir: &Path, paths: &[&str]) -> Result<(), git::GitError> {
    let mut locks = git::unstaged_files(workdir).unwrap_or_default();
    locks.retain(|path| {
        let name = path.rsplit('/').next();
        matches!(name, Some("package-lock.json" | "npm-shrinkwrap.json"))
    });
    let locks = locks.iter().map(String::as_str);
    let paths: Vec<_> = paths.iter().copied().chain(locks).collect();
    git::stage_files(workdir, &paths)
}

/// Name each tracked file with a change that the release commit does not have.
pub(super) fn warn(workdir: &Path) {
    for path in git::unstaged_files(workdir).unwrap_or_default() {
        ui::warning(&format!("{path} changed and is not in the release commit"));
    }
}
