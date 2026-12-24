//! Writes of version files. A failure stops the bump.

use std::io;
use std::path::{Path, PathBuf};

/// A version file that cannot be written.
#[derive(Debug)]
pub struct VersionFileFailure {
    path: PathBuf,
    source: io::Error,
}

impl VersionFileFailure {
    /// A failure with a cause that is not an I/O error.
    pub(super) fn other(path: PathBuf, cause: &str) -> Self {
        let source = io::Error::other(cause);
        Self { path, source }
    }

    /// The message for the user, with the path relative to `root`.
    pub fn message(&self, root: &Path) -> String {
        let path = self.path.strip_prefix(root).unwrap_or(&self.path);
        format!("cannot write {}: {}", path.display(), self.source)
    }
}

pub(super) fn write(path: &Path, content: &str) -> Result<(), VersionFileFailure> {
    std::fs::write(path, content).map_err(|source| VersionFileFailure {
        path: path.to_path_buf(),
        source,
    })
}
