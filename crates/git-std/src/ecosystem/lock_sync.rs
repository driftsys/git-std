//! Lock-file synchronisation after version files changed.

use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

use super::packages::canonical;
use super::{SyncOutcome, all_ecosystems, node};
use crate::{git, ui};

/// Sync the lock files in `directory` of `repository` that belong to the ecosystems
/// in `names`, and report the results.
///
/// Returns the paths of the synced files for the release commit, relative to the
/// repository. A file that Git ignores is synced, but not returned.
fn sync_locks(repository: &Path, directory: &str, names: &[&str]) -> Vec<String> {
    let root = repository.join(directory);
    let (prefix, place) = if directory.is_empty() {
        (String::new(), String::new())
    } else {
        (format!("{directory}/"), format!(" in {directory}/"))
    };
    let mut released = Vec::new();
    for eco in all_ecosystems() {
        if !names.contains(&eco.name()) {
            continue;
        }
        for outcome in eco.sync_lock(&root) {
            match outcome {
                SyncOutcome::Synced { lock_file } => {
                    let path = format!("{prefix}{lock_file}");
                    ui::item("Synced:", &path);
                    if !git::is_ignored(&root, &lock_file) {
                        released.push(path);
                    }
                }
                SyncOutcome::ToolMissing {
                    lock_file, hint, ..
                } => {
                    ui::warning(&format!(
                        "{prefix}{lock_file} not synced \u{2014} run '{hint}'{place}"
                    ));
                }
                SyncOutcome::Failed {
                    lock_file,
                    exit_code,
                } => {
                    ui::warning(&format!(
                        "{prefix}{lock_file} sync failed (exit {exit_code})"
                    ));
                }
                SyncOutcome::NoLockFile => {}
            }
        }
    }
    released
}

/// Names of the ecosystems in the repository root that are also used in one of
/// `directories`. The root itself does not count as such a directory.
pub(crate) fn root_ecosystems_used_in(root: &Path, directories: &[PathBuf]) -> Vec<&'static str> {
    let is_root = |dir: &Path| canonical(dir) == canonical(root);
    all_ecosystems()
        .iter()
        .filter(|eco| eco.detect(root))
        .filter(|eco| {
            directories
                .iter()
                .any(|dir| !is_root(dir) && eco.detect(dir))
        })
        .map(|eco| eco.name())
        .collect()
}

/// The `Cargo.lock` files in the directories of `manifests` and above them,
/// without the one in `root`. All paths are relative to `root`.
pub(crate) fn nested_lock_files<'a>(
    root: &Path,
    manifests: impl IntoIterator<Item = &'a PathBuf>,
) -> BTreeSet<String> {
    manifests
        .into_iter()
        .flat_map(|manifest| manifest.ancestors().skip(1))
        .filter(|dir| !dir.as_os_str().is_empty())
        .filter(|dir| root.join(dir).join("Cargo.lock").exists())
        .map(|dir| format!("{}/Cargo.lock", with_slashes(dir)))
        .collect()
}

/// `path` with `/` between its components on each platform, without `.`.
pub(super) fn with_slashes(path: &Path) -> String {
    path.components()
        .filter(|part| *part != Component::CurDir)
        .map(|part| part.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

/// The lock-file syncs of a bump, at most one for each ecosystem in a
/// directory.
#[derive(Default)]
pub(crate) struct LockSyncs {
    directories: Vec<(String, Vec<&'static str>)>,
}

impl LockSyncs {
    /// Add `ecosystems` in `directory`, a path relative to the repository root.
    pub(crate) fn add(&mut self, directory: &str, ecosystems: Vec<&'static str>) {
        let directory = with_slashes(Path::new(directory));
        match self.directories.iter_mut().find(|(d, _)| *d == directory) {
            Some((_, names)) => names.extend(ecosystems),
            None => self.directories.push((directory, ecosystems)),
        }
    }

    /// Add the crates in `manifests`, which can have their own lock files.
    pub(crate) fn add_crates(&mut self, root: &Path, manifests: &[PathBuf]) {
        for lock in nested_lock_files(root, manifests) {
            let directory = lock.trim_end_matches("/Cargo.lock");
            self.add(directory, vec!["rust"]);
        }
    }

    /// Add the nearest Node lock file at or above each `package.json` in `changed`, up
    /// to `root`. The lock file of a workspace can be in a subdirectory. One without a
    /// `package.json` next to it does not count: npm and yarn would destroy it, or
    /// write another one.
    pub(crate) fn add_node(&mut self, root: &Path, changed: &[PathBuf]) {
        let manifests = changed
            .iter()
            .filter(|path| path.ends_with("package.json"))
            .filter_map(|path| path.strip_prefix(root).ok());
        for manifest in manifests {
            let mut directories = manifest.ancestors().skip(1);
            let is_synced = |dir: &&Path| {
                let dir = root.join(dir);
                node::has_lock_file(&dir) && dir.join("package.json").is_file()
            };
            if let Some(dir) = directories.find(is_synced) {
                self.add(&with_slashes(dir), vec!["node"]);
            }
        }
    }

    /// Run the syncs. Returns the paths of the synced files for the release
    /// commit, relative to the repository root.
    pub(crate) fn run(&self, repository: &Path) -> Vec<String> {
        let mut released = Vec::new();
        for (directory, names) in &self.directories {
            released.extend(sync_locks(repository, directory, names));
        }
        released
    }
}
