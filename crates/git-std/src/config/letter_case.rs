//! Names that differ only in letter case.

use super::PackageConfig;
use std::path::Path;

use super::without_dots;

/// Whether both names open one file or directory.
#[cfg(unix)]
pub(crate) fn is_same_file(first: &Path, second: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    matches!((first.metadata(), second.metadata()), (Ok(a), Ok(b))
        if a.dev() == b.dev() && a.ino() == b.ino())
}

/// Whether both names open one file or directory.
#[cfg(not(unix))]
pub(crate) fn is_same_file(first: &Path, second: &Path) -> bool {
    matches!((first.canonicalize(), second.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

/// Keep one package for two spellings of a directory. A path through a link stays a package
/// of its own.
pub(super) fn merge_spellings(root: &Path, packages: &mut Vec<PackageConfig>) {
    let mut index = 0;
    while index < packages.len() {
        let path = without_dots(Path::new(&packages[index].path));
        let folded = path.to_string_lossy().to_lowercase();
        let earlier = packages[..index].iter().position(|package| {
            let other = without_dots(Path::new(&package.path));
            other != path
                && other.to_string_lossy().to_lowercase() == folded
                && is_same_file(&root.join(&path), &root.join(&other))
                && !is_behind_link(root, &path)
                && !is_behind_link(root, &other)
        });
        if let Some(earlier) = earlier {
            let package = packages.remove(index);
            if spelled_as_on_disk(root, &path) {
                packages[earlier] = package;
            }
        } else {
            index += 1;
        }
    }
}

fn is_behind_link(root: &Path, path: &Path) -> bool {
    path.ancestors()
        .filter(|part| !part.as_os_str().is_empty())
        .any(|part| root.join(part).is_symlink())
}

fn spelled_as_on_disk(root: &Path, path: &Path) -> bool {
    let mut parent = root.to_path_buf();
    for name in path.iter() {
        if !std::fs::read_dir(&parent)
            .is_ok_and(|entries| entries.flatten().any(|entry| entry.file_name() == name))
        {
            return false;
        }
        parent.push(name);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[cfg(unix)]
    #[test]
    fn links_are_found_in_each_part() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("mods/core")).unwrap();
        std::os::unix::fs::symlink("mods", dir.path().join("link")).unwrap();
        assert!(is_behind_link(dir.path(), Path::new("link/core")));
        assert!(is_behind_link(dir.path(), Path::new("link")));
        assert!(!is_behind_link(dir.path(), Path::new("mods/core")));
    }

    #[cfg(unix)]
    #[test]
    fn file_identity() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("file");
        let hard = dir.path().join("hard");
        let link = dir.path().join("link");
        let other = dir.path().join("other");
        fs::write(&file, "").unwrap();
        fs::write(&other, "").unwrap();
        fs::hard_link(&file, &hard).unwrap();
        std::os::unix::fs::symlink(&file, &link).unwrap();
        assert!(is_same_file(&file, &hard));
        assert!(is_same_file(&file, &link));
        assert!(!is_same_file(&file, &other));
        assert!(!is_same_file(&file, &dir.path().join("missing")));
    }

    fn packages(paths: &[&str]) -> Vec<PackageConfig> {
        paths
            .iter()
            .map(|path| PackageConfig {
                name: path.to_lowercase(),
                path: (*path).into(),
                ..Default::default()
            })
            .collect()
    }

    #[test]
    fn disk_spelling_and_position() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("mods/core")).unwrap();
        if !dir.path().join("mods/Core").exists() {
            return;
        }
        for (paths, kept) in [
            (["mods/Core", "third", "mods/core"], "mods/core"),
            (["mods/core", "third", "mods/Core"], "mods/core"),
            (["mods/core", "third", "Mods/core"], "mods/core"),
            (["mods/CORE", "third", "mods/Core"], "mods/CORE"),
        ] {
            let mut members = packages(&paths);
            merge_spellings(dir.path(), &mut members);
            assert_eq!(
                members.iter().map(|p| p.path.as_str()).collect::<Vec<_>>(),
                [kept, "third"]
            );
        }
    }

    #[test]
    fn different_or_missing_directories_stay_separate() {
        let dir = tempfile::tempdir().unwrap();
        let mut members = packages(&["mods/Core", "mods/core"]);
        merge_spellings(dir.path(), &mut members);
        assert_eq!(members.len(), 2);
        fs::create_dir_all(dir.path().join("mods/core")).unwrap();
        if dir.path().join("mods/Core").exists() {
            return;
        }
        fs::create_dir(dir.path().join("mods/Core")).unwrap();
        merge_spellings(dir.path(), &mut members);
        assert_eq!(members.len(), 2);
        #[cfg(unix)]
        {
            fs::remove_dir(dir.path().join("mods/Core")).unwrap();
            std::os::unix::fs::symlink("core", dir.path().join("mods/Core")).unwrap();
            for _ in 0..2 {
                merge_spellings(dir.path(), &mut members);
                assert_eq!(members.len(), 2);
                members.reverse();
            }
        }
    }
}
