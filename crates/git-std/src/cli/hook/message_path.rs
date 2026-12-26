//! The path of the message file for `{msg}` in a hook command.

use std::path::Path;

/// The prefix of the temporary directory.
#[cfg(unix)]
const PREFIX: &str = "git-std-";

/// A path that `sh` reads as one word wherever it stands in a command.
pub(super) struct MessagePath {
    pub(super) text: String,
    /// Has a link to the directory of the file, and exists until the value is dropped.
    _links: Option<tempfile::TempDir>,
}

impl MessagePath {
    /// A path with special characters, for example a space, is replaced by one through
    /// a link to its directory. If that is not possible, the path stays as it is.
    pub(super) fn new(path: &str) -> Self {
        if !is_plain(path)
            && let Some(message_path) = through_link(Path::new(path))
        {
            return message_path;
        }
        Self {
            text: path.to_string(),
            _links: None,
        }
    }
}

#[cfg(unix)]
fn through_link(path: &Path) -> Option<MessagePath> {
    let directory = std::path::absolute(path.parent()?).ok()?;
    let links = tempfile::Builder::new().prefix(PREFIX).tempdir().ok()?;
    let link = links.path().join("m");
    std::os::unix::fs::symlink(directory, &link).ok()?;
    let text = link.join(path.file_name()?).to_str()?.to_string();
    is_plain(&text).then_some(MessagePath {
        text,
        _links: Some(links),
    })
}

/// A link needs a permission that most users of Windows do not have.
#[cfg(not(unix))]
fn through_link(_: &Path) -> Option<MessagePath> {
    None
}

fn is_plain(path: &str) -> bool {
    path.chars()
        .all(|c| c.is_alphanumeric() || "/._-+=:@%,".contains(c))
}
