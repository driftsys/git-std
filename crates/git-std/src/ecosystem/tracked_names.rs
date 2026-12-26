//! The check that Git tracks a version file with the case of its entry.

use std::cell::OnceCell;
use std::path::{Component, Path};

use super::{VersionFileFailure, file_io};
use crate::git;

/// The names of the files that Git tracks in a repository. Git gives them once, for the
/// first file that is checked.
pub(crate) struct TrackedNames<'a> {
    repository: &'a Path,
    names: OnceCell<Vec<String>>,
}

impl<'a> TrackedNames<'a> {
    pub fn new(repository: &'a Path) -> Self {
        Self {
            repository,
            names: OnceCell::new(),
        }
    }

    /// Fail if Git tracks the file `path`, which an entry of the root or a package in
    /// `root` names, only with another case. Git does not add a change to a release
    /// commit with such a name.
    pub(super) fn refuse_other_case(
        &self,
        root: &Path,
        path: &Path,
    ) -> Result<(), VersionFileFailure> {
        let Some(name) = self.name_of(path) else {
            return Ok(());
        };
        // If Git fails, the bump does not stop here.
        let names = self
            .names
            .get_or_init(|| git::tracked_files(self.repository, "*").unwrap_or_default());
        if names.contains(&name) {
            return Ok(());
        }
        // The case of the path of a package is not a part of this check.
        let in_root = self
            .name_of(root)
            .and_then(|root| Path::new(&name).strip_prefix(root).ok());
        let folded = name.to_lowercase();
        let other = names.iter().find(|other| {
            other.to_lowercase() == folded
                && !in_root.is_some_and(|entry| Path::new(other).ends_with(entry))
                && self.is_same_file(path, &self.repository.join(other))
        });
        match other {
            Some(other) => Err(VersionFileFailure::update(
                path,
                &format!("Git tracks the file as {other}"),
            )),
            None => Ok(()),
        }
    }

    /// `path` relative to the repository, with `/`, and without `.` and `..`. The letters
    /// stay as they are. `None` outside the repository.
    fn name_of(&self, path: &Path) -> Option<String> {
        let mut parts = Vec::new();
        for component in path.strip_prefix(self.repository).ok()?.components() {
            match component {
                Component::Normal(part) => parts.push(part.to_str()?),
                Component::ParentDir => drop(parts.pop()?),
                _ => {}
            }
        }
        Some(parts.join("/"))
    }

    /// Whether both names open one file. A tracked link is another file than its target.
    fn is_same_file(&self, path: &Path, tracked: &Path) -> bool {
        file_io::refuse_link(self.repository, tracked).is_ok()
            && matches!((path.canonicalize(), tracked.canonicalize()), (Ok(a), Ok(b)) if a == b)
    }
}
