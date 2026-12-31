//! Letter-case collisions in tag names.

use std::path::Path;

use super::cmd::git;

/// Whether two tags that differ only in letter case are one file in this
/// repository.
pub fn ignores_letter_case(dir: &Path) -> bool {
    git(dir, &["config", "--type=bool", "--get", "core.ignorecase"])
        .is_ok_and(|value| value == "true")
        && !git(dir, &["config", "--get", "extensions.refstorage"])
            .is_ok_and(|value| value == "reftable")
}

/// The directory below `refs/tags` in which Git would store `name` with
/// another letter case, for example `Web/` for `web/v1.0.1`.
pub fn other_case_tag_directory(dir: &Path, name: &str) -> Option<String> {
    let (directories, _) = name.rsplit_once('/')?;
    // Git gives a path that is absolute or relative to `dir`.
    let mut current = dir.join(git(dir, &["rev-parse", "--git-path", "refs/tags"]).ok()?);
    let mut prefix = String::new();
    for part in directories.split('/') {
        let mut other_case = None;
        let mut exact = false;
        for entry in std::fs::read_dir(&current).ok()? {
            let entry = entry.ok()?;
            if !entry.file_type().ok()?.is_dir() {
                continue;
            }
            let filename = entry.file_name();
            let Some(filename) = filename.to_str() else {
                continue;
            };
            if filename == part {
                exact = true;
                break;
            }
            if filename.to_lowercase() == part.to_lowercase() {
                other_case = Some(filename.to_owned());
            }
        }
        if !exact {
            return other_case.map(|directory| format!("{prefix}{directory}/"));
        }
        current.push(part);
        prefix.push_str(part);
        prefix.push('/');
    }
    None
}

/// Explain why a tag would be stored with another letter case.
pub fn tag_directory_error(dir: &Path, name: &str) -> Option<String> {
    let directory = other_case_tag_directory(dir, name)?;
    let count = directory.matches('/').count();
    let (end, _) = name.match_indices('/').nth(count - 1)?;
    let stored = format!("{directory}{}", &name[end + 1..]);
    Some(format!(
        "tag '{name}' cannot be created: Git would store it as '{stored}', because \
         the directory '{directory}' is in refs/tags and this file system ignores \
         letter case (run \"git pack-refs --all\"; if the directory is still there, \
         it holds no tag and can be removed)"
    ))
}

/// How two tag names collide on a file system that ignores letter case.
#[derive(Debug, PartialEq, Eq)]
pub enum CaseCollision {
    /// The complete names differ only in letter case.
    Name,
    /// Leading directory parts differ only in letter case.
    Directory,
}

/// Compare two tag names without folding their directory structure.
pub fn case_collision(first: &str, second: &str) -> Option<CaseCollision> {
    if first == second {
        return None;
    }
    if first.to_lowercase() == second.to_lowercase() {
        return Some(CaseCollision::Name);
    }
    collision_directories(first, second).map(|_| CaseCollision::Directory)
}

/// The first directory prefixes that differ only in letter case.
pub fn collision_directories<'a>(first: &'a str, second: &'a str) -> Option<(&'a str, &'a str)> {
    let ends = |name: &'a str| name.match_indices('/').map(|(index, _)| index + 1);
    for (a, b) in ends(first).zip(ends(second)) {
        let first = &first[..a];
        let second = &second[..b];
        if first.to_lowercase() != second.to_lowercase() {
            break;
        }
        if first != second {
            return Some((first, second));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_tag_directories() {
        let repo = tempfile::tempdir().unwrap();
        let dir = repo.path();
        git(dir, &["init"]).unwrap();
        let tags = dir.join(".git/refs/tags");
        std::fs::create_dir_all(tags.join("Exact/Web")).unwrap();
        std::fs::write(tags.join("File"), "").unwrap();
        for (name, expected) in [
            ("Exact/Web/v1", None),
            ("exact/Web/v1", Some("Exact/")),
            ("Exact/web/v1", Some("Exact/Web/")),
            ("missing/v1", None),
            ("file/v1", None),
            ("exact", None),
        ] {
            assert_eq!(
                other_case_tag_directory(dir, name).as_deref(),
                expected,
                "{name}"
            );
        }
        std::fs::remove_dir_all(tags).unwrap();
        assert_eq!(other_case_tag_directory(dir, "exact/v1"), None);
    }

    #[test]
    fn compares_tag_names_and_directories() {
        use CaseCollision::{Directory, Name};
        for (first, second, expected) in [
            ("Web@1.0.0", "web@1.0.0", Some(Name)),
            ("web/v1.0.1", "Web/v1.0.0", Some(Directory)),
            ("@Acme/x@1.0.0", "@acme/y@2.0.0", Some(Directory)),
            ("Web@1.0.0", "web@2.0.0", None),
            ("web/v1.0.0", "web/v2.0.0", None),
            ("a/Web/v1", "b/web/v1", None),
            ("web/v1", "web/v1", None),
            ("a/Web/v1", "a/web/v2", Some(Directory)),
            ("Web/v1", "web/v1", Some(Name)),
        ] {
            assert_eq!(case_collision(first, second), expected, "{first}, {second}");
        }
        assert_eq!(
            collision_directories("A/B/v1", "a/b/v2"),
            Some(("A/", "a/"))
        );
    }
}
