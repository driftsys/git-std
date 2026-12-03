//! File changes in the work tree that the fix-mode stash dance makes itself.

use std::path::Path;

/// Remove the files at `paths`, which are relative to `root`, the top of the
/// work tree. A file that is already gone is not an error.
///
/// Only the entry at each path is removed: a symbolic link is removed, not
/// its target.
pub(super) fn remove_files(root: &Path, paths: &[String]) -> Result<(), String> {
    for path in paths {
        match std::fs::remove_file(root.join(path)) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(format!("failed to prepare stash apply for {path}: {error}"));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::remove_files;

    #[test]
    fn remove_files_removes_files_under_the_root_and_ignores_missing_ones() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir(root.path().join("dir")).unwrap();
        std::fs::write(root.path().join("dir/present.txt"), "x").unwrap();
        let paths = ["missing.txt", "dir/present.txt"].map(String::from);

        assert_eq!(remove_files(root.path(), &paths), Ok(()));

        assert!(!root.path().join("dir/present.txt").exists());
        assert!(root.path().join("dir").exists());
    }

    #[cfg(unix)]
    #[test]
    fn remove_files_removes_a_symbolic_link_and_keeps_its_target() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("target.txt"), "kept").unwrap();
        std::os::unix::fs::symlink("target.txt", root.path().join("link.txt")).unwrap();

        assert_eq!(remove_files(root.path(), &["link.txt".to_string()]), Ok(()));

        assert!(root.path().join("link.txt").symlink_metadata().is_err());
        assert_eq!(
            std::fs::read_to_string(root.path().join("target.txt")).unwrap(),
            "kept"
        );
    }
}
