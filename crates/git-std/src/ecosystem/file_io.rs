//! Reads and writes of version files. A failure stops the bump.

use std::io;
use std::path::{Path, PathBuf};

use standard_version::VersionFile;

use super::syntax::readable_toml;

/// A version file that cannot be read or written.
#[derive(Debug)]
pub struct VersionFileFailure {
    path: PathBuf,
    action: Action,
    source: io::Error,
}

#[derive(Debug, PartialEq)]
enum Action {
    Read,
    Write,
    /// The file must not be written.
    Update,
}

impl VersionFileFailure {
    /// A failure with a cause that is not an I/O error.
    pub(super) fn other(path: PathBuf, cause: &str) -> Self {
        let source = io::Error::other(cause);
        Self {
            path,
            action: Action::Write,
            source,
        }
    }

    /// A file that the bump must not write, because of `cause`.
    pub(super) fn update(path: &Path, cause: &str) -> Self {
        Self {
            path: path.to_path_buf(),
            action: Action::Update,
            source: io::Error::other(cause),
        }
    }

    pub(crate) fn read(path: &Path, source: io::Error) -> Self {
        Self {
            path: path.to_path_buf(),
            action: Action::Read,
            source,
        }
    }

    /// Whether the file cannot be read.
    pub fn is_read(&self) -> bool {
        self.action == Action::Read
    }

    /// The message for the user, with the path relative to `root`.
    pub fn message(&self, root: &Path) -> String {
        let path = self.path.strip_prefix(root).unwrap_or(&self.path);
        let action = match self.action {
            Action::Read => "read",
            Action::Write => "write",
            Action::Update => "update",
        };
        format!("cannot {action} {}: {}", path.display(), self.source)
    }
}

pub(super) fn write(path: &Path, content: &str) -> Result<(), VersionFileFailure> {
    std::fs::write(path, content).map_err(|source| VersionFileFailure {
        path: path.to_path_buf(),
        action: Action::Write,
        source,
    })
}

/// Fail if `path` is a symbolic link, or is behind one inside `repository`. The bump
/// would change the target, and Git cannot add it at `path` to the release commit.
pub(super) fn refuse_link(repository: &Path, path: &Path) -> Result<(), VersionFileFailure> {
    // Links above the repository are no problem.
    let mut directories = path
        .ancestors()
        .skip(1)
        .take_while(|dir| *dir != repository && dir.starts_with(repository));
    if path.is_symlink() || directories.any(Path::is_symlink) {
        return Err(VersionFileFailure::update(path, "symbolic link"));
    }
    Ok(())
}

/// The content of a file that must have a version.
pub(super) fn read(path: &Path) -> Result<String, VersionFileFailure> {
    std::fs::read_to_string(path).map_err(|source| VersionFileFailure::read(path, source))
}

/// The content of a file that can have a version for `engine`. `None` if it is not
/// valid UTF-8 and has no version. A TOML file does not have to be valid for this.
pub(super) fn read_candidate(
    path: &Path,
    engine: &dyn VersionFile,
) -> Result<Option<String>, VersionFileFailure> {
    let is_toml = path
        .extension()
        .is_some_and(|extension| extension == "toml");
    read_if(path, |content| {
        engine.detect(content) || is_toml && engine.detect(&readable_toml(content).to_string())
    })
}

/// Like [`read_candidate`], with `has_version` in place of an engine.
pub(super) fn read_if(
    path: &Path,
    has_version: impl Fn(&str) -> bool,
) -> Result<Option<String>, VersionFileFailure> {
    let source = match std::fs::read_to_string(path) {
        Ok(content) => return Ok(Some(content)),
        Err(source) => source,
    };
    if source.kind() == io::ErrorKind::InvalidData
        && let Ok(bytes) = std::fs::read(path)
        // In UTF-16, no version is visible.
        && !bytes.starts_with(&[0xff, 0xfe])
        && !bytes.starts_with(&[0xfe, 0xff])
        && !has_version(&String::from_utf8_lossy(&bytes))
    {
        return Ok(None);
    }
    Err(VersionFileFailure::read(path, source))
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;

    #[test]
    fn only_links_inside_the_repository_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("real/repo/sub")).unwrap();
        symlink("real", dir.path().join("link")).unwrap();
        let repository = dir.path().join("link/repo");
        symlink("sub", repository.join("inside")).unwrap();

        assert!(refuse_link(&repository, &repository.join("sub/a.txt")).is_ok());
        assert!(refuse_link(&repository, &repository.join("inside/a.txt")).is_err());
    }
}
