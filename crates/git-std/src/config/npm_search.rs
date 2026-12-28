//! The search for the directories that an entry of an npm workspace with a wildcard can
//! match.

use std::path::Path;

use glob::{MatchOptions, Pattern};

use super::npm_workspace::WILDCARDS;

/// The options for one name of a pattern. They also match a hidden name.
const NAME: MatchOptions = MatchOptions {
    case_sensitive: true,
    require_literal_separator: true,
    require_literal_leading_dot: false,
};

/// The directories that `pattern` can match: the start, which is the part of the pattern
/// before its first name with a wildcard, except the root, and directories below the
/// start. For each name of the pattern after the start, the search goes down one level,
/// into the directories that this name matches. From a name `**` on, it goes into every
/// directory, to any depth. The result is sorted and has `/` between the names.
///
/// Below the start, the search does not enter and does not give a directory
/// `node_modules`, a link, or a name that is not UTF-8. So it ends, and it gives no
/// directory two times. The start itself can be a link. The search enters hidden
/// directories. Unlike the `glob` crate, it does not give `.` or `..` for a wildcard.
pub(super) fn directories(root: &Path, pattern: &str) -> Vec<String> {
    let mut found = Vec::new();
    search(root, pattern, &mut found);
    found.sort();
    found
}

/// Add the directories for [`directories`], and return the number of directories read.
fn search(root: &Path, pattern: &str, found: &mut Vec<String>) -> usize {
    let wildcard = pattern.find(WILDCARDS).unwrap_or(pattern.len());
    let (start, below) = match pattern[..wildcard].rsplit_once('/') {
        Some((start, _)) => (start, &pattern[start.len() + 1..]),
        None => ("", pattern),
    };
    // Nothing below `node_modules` is used. The operating system resolves the start.
    if start.split('/').any(|name| name == "node_modules") || !root.join(start).is_dir() {
        return 0;
    }
    let names: Vec<&str> = below.split('/').collect();
    walk(root, start, &names, found)
}

/// Add `directory`, except the root, and the directories below it that `names` can match.
/// Return the number of directories read.
fn walk(root: &Path, directory: &str, names: &[&str], found: &mut Vec<String>) -> usize {
    let prefix = if directory.is_empty() {
        String::new()
    } else {
        found.push(directory.to_string());
        format!("{directory}/")
    };
    let Some((name, rest)) = names.split_first() else {
        return 0;
    };
    // From `**` on, each directory can match, at any depth.
    let (name, rest) = match *name {
        "**" => (None, names),
        name => match Pattern::new(name) {
            Ok(name) => (Some(name), rest),
            Err(_) => return 0,
        },
    };
    let children = std::fs::read_dir(root.join(directory));
    let is_searched = |child: &std::fs::DirEntry| {
        let child_name = child.file_name();
        let child_name = child_name.to_str()?;
        let is_matched = name
            .as_ref()
            .is_none_or(|name| name.matches_with(child_name, NAME));
        // This type is the one of a link itself.
        let is_directory = child.file_type().is_ok_and(|kind| kind.is_dir());
        (child_name != "node_modules" && is_matched && is_directory)
            .then(|| format!("{prefix}{child_name}"))
    };
    // The directory is closed before the search goes down.
    let children: Vec<String> = children
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|child| is_searched(&child))
        .collect();
    let below = children.iter().map(|child| walk(root, child, rest, found));
    1 + below.sum::<usize>()
}

#[cfg(test)]
mod tests {
    use super::{directories, search};

    /// The search opens a directory only if the names of the pattern before `**` match
    /// its path: a large directory that no name matches costs nothing.
    #[test]
    fn the_search_reads_only_the_directories_that_the_names_match() {
        let root = tempfile::tempdir().unwrap();
        for directory in [
            "x/b1/c/d/e",
            "x/other/c/d",
            "x/other/deep/deeper",
            "y/b2/c",
            "x/node_modules/m",
        ] {
            std::fs::create_dir_all(root.path().join(directory)).unwrap();
        }

        // The root, `x`, `y`, `x/b1`, `y/b2`, `x/b1/c` and `y/b2/c`.
        let mut found = Vec::new();
        assert_eq!(search(root.path(), "*/b*/c/d", &mut found), 7);
        found.sort();
        let expected = ["x", "x/b1", "x/b1/c", "x/b1/c/d", "y", "y/b2", "y/b2/c"];
        assert_eq!(found, expected);

        // Below `**`, each directory can match.
        let mut found = Vec::new();
        assert_eq!(search(root.path(), "x/b*/**/d", &mut found), 5);
        assert_eq!(search(root.path(), "x/node_modules/*", &mut found), 0);
    }

    #[test]
    fn the_search_stops_at_the_depth_of_the_pattern() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("packages/a/sub/deep")).unwrap();
        std::fs::create_dir_all(root.path().join("packages/node_modules/m")).unwrap();
        std::fs::write(root.path().join("packages/file"), "").unwrap();

        for (pattern, expected) in [
            ("packages/*", &["packages", "packages/a"][..]),
            (
                "packages/*/s*",
                &["packages", "packages/a", "packages/a/sub"],
            ),
            (
                "packages/**",
                &[
                    "packages",
                    "packages/a",
                    "packages/a/sub",
                    "packages/a/sub/deep",
                ],
            ),
            ("p*/a", &["packages", "packages/a"]),
            ("none/*", &[]),
        ] {
            assert_eq!(directories(root.path(), pattern), expected, "{pattern}");
        }
    }

    /// The pattern `.*` must not match `.` or `..`: the search stays in the repository.
    #[test]
    fn a_hidden_pattern_does_not_search_the_root_again_or_its_parent() {
        let outer = tempfile::tempdir().unwrap();
        let root = outer.path().join("repo");
        for directory in [".x", "repo/.tools/z", "repo/visible"] {
            let directory = outer.path().join(directory);
            std::fs::create_dir_all(&directory).unwrap();
            std::fs::write(directory.join("package.json"), "{}").unwrap();
        }

        let found = directories(&root, ".*/**");

        assert!(found.contains(&".tools".to_string()), "{found:?}");
        assert!(found.contains(&".tools/z".to_string()), "{found:?}");
        let names = found.iter().flat_map(|path| path.split('/'));
        let outside: Vec<_> = names
            .filter(|name| [".", "..", ".x"].contains(name))
            .collect();
        assert!(outside.is_empty(), "{found:?}");
    }
}
