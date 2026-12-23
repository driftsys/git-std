//! Lock-file synchronisation after version files changed.

use std::path::{Path, PathBuf};

use super::{Ecosystem, SyncOutcome, all_ecosystems};
use crate::ui;

/// Sync the lock files of one ecosystem in `root`, report the result, and add
/// the names of the synced files to `synced_locks`.
pub(super) fn sync_ecosystem(eco: &dyn Ecosystem, root: &Path, synced_locks: &mut Vec<String>) {
    for outcome in eco.sync_lock(root) {
        match outcome {
            SyncOutcome::Synced { lock_file } => {
                ui::item("Synced:", &lock_file);
                synced_locks.push(lock_file);
            }
            SyncOutcome::ToolMissing {
                lock_file, hint, ..
            } => {
                ui::warning(&format!("{lock_file} not synced \u{2014} run '{hint}'"));
            }
            SyncOutcome::Failed {
                lock_file,
                exit_code,
            } => {
                ui::warning(&format!("{lock_file} sync failed (exit {exit_code})"));
            }
            SyncOutcome::NoLockFile => {}
        }
    }
}

/// Sync the lock files in the workspace root after the packages in
/// `package_dirs` got new versions. Returns the names of the synced files.
///
/// Leaves out the ecosystems that none of these packages use, and those in
/// `already_tried`.
pub(crate) fn sync_workspace_locks(
    root: &Path,
    package_dirs: &[PathBuf],
    already_tried: &[&str],
) -> Vec<String> {
    let mut synced_locks = Vec::new();
    for eco in all_ecosystems() {
        if eco.detect(root)
            && !already_tried.contains(&eco.name())
            && package_dirs.iter().any(|dir| eco.detect(dir))
        {
            sync_ecosystem(eco.as_ref(), root, &mut synced_locks);
        }
    }
    synced_locks
}
