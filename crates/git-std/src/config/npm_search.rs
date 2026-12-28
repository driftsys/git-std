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
/// A name without a wildcard before the first `**` is not compared with the names in the
/// directory: the operating system looks it up, and the result has the name as the pattern
/// writes it.
///
/// Below the start, the search does not enter a directory `node_modules` or a link, and
/// does not give a directory `node_modules` or a name that is not UTF-8. It gives a link to
/// a directory as a result, also one that such a name gives. So it ends, and it gives no
/// path two times. The start itself can be a link. The search enters hidden directories.
/// Unlike the `glob` crate, it does not give `.` or `..` for a wildcard.
pub(super) fn search(root: &Path, pattern: &str) -> Search {
    let mut found = Search::default();
    walk_from_start(root, pattern, &mut found);
    found.directories.sort();
    found
}

/// The result of [`search`].
#[derive(Default)]
pub(super) struct Search {
    pub(super) directories: Vec<String>,
    /// Whether the search did not enter a link to a directory although the pattern has
    /// more names after it. The pattern can then match directories behind the link.
    pub(super) stops_at_link: bool,
}

impl Search {
    /// Add the link `path`, which the search does not enter. `rest` has the names of the
    /// pattern after the one that matched the link.
    fn add_link(&mut self, path: String, rest: &[&str]) {
        self.directories.push(path);
        self.stops_at_link |= !rest.is_empty();
    }
}

/// Add the directories for [`search`], and return the number of directories read.
fn walk_from_start(root: &Path, pattern: &str, found: &mut Search) -> usize {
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
fn walk(root: &Path, directory: &str, names: &[&str], found: &mut Search) -> usize {
    let prefix = if directory.is_empty() {
        String::new()
    } else {
        found.directories.push(directory.to_string());
        format!("{directory}/")
    };
    let Some((name, rest)) = names.split_first() else {
        return 0;
    };
    if *name != "**" && !name.contains(WILDCARDS) {
        return fixed(root, &format!("{prefix}{name}"), name, rest, found);
    }
    // Keep `**` for recursion. For a link, only the names after it count.
    let (name, next_names) = match *name {
        "**" => (None, names),
        name => match Pattern::new(name) {
            Ok(name) => (Some(name), rest),
            Err(_) => return 0,
        },
    };
    let children = std::fs::read_dir(root.join(directory));
    // The path of a child that the name matches, and whether the child is a link.
    let matched = |child: &std::fs::DirEntry| {
        let child_name = child.file_name();
        let child_name = child_name.to_str()?;
        let is_matched = name
            .as_ref()
            .is_none_or(|name| name.matches_with(child_name, NAME));
        // This type is the one of a link itself.
        let kind = child.file_type().ok()?;
        let is_link = kind.is_symlink() && child.path().is_dir();
        (child_name != "node_modules" && is_matched && (kind.is_dir() || is_link))
            .then(|| (format!("{prefix}{child_name}"), is_link))
    };
    // The directory is closed before the search goes down.
    let children: Vec<(String, bool)> = children
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|child| matched(&child))
        .collect();
    let mut read = 1;
    for (child, is_link) in children {
        if is_link {
            // A link is a result, but the search does not go into it.
            found.add_link(child, rest);
        } else {
            read += walk(root, &child, next_names, found);
        }
    }
    read
}

/// The search for `path`, whose last name `name` has no wildcard. The operating system
/// looks the name up, so the directory that contains it is not read.
fn fixed(root: &Path, path: &str, name: &str, rest: &[&str], found: &mut Search) -> usize {
    if name == "node_modules" {
        return 0;
    }
    let target = root.join(path);
    match target.symlink_metadata() {
        Ok(kind) if kind.is_dir() => walk(root, path, rest, found),
        Ok(kind) if kind.is_symlink() && target.is_dir() => {
            found.add_link(path.to_string(), rest);
            0
        }
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{Search, search, walk_from_start};

    fn directories(root: &Path, pattern: &str) -> Vec<String> {
        search(root, pattern).directories
    }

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

        // The root, `x` and `y`. The names `c` and `d` need no directory to be read.
        let mut found = Search::default();
        assert_eq!(walk_from_start(root.path(), "*/b*/c/d", &mut found), 3);
        found.directories.sort();
        let expected = ["x", "x/b1", "x/b1/c", "x/b1/c/d", "y", "y/b2", "y/b2/c"];
        assert_eq!(found.directories, expected);

        // Below `**`, each directory can match.
        let mut found = Search::default();
        assert_eq!(walk_from_start(root.path(), "x/b*/**/d", &mut found), 5);
        assert_eq!(
            walk_from_start(root.path(), "x/node_modules/*", &mut found),
            0
        );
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
            .filter(|name| [".", "..", ".x", "visible"].contains(name))
            .collect();
        assert!(outside.is_empty(), "{found:?}");
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_a_directory_is_a_result_and_is_not_searched() {
        use std::os::unix::fs::symlink;
        let root = tempfile::tempdir().unwrap();
        for directory in ["packages/a/sub", "shared/l/inner"] {
            std::fs::create_dir_all(root.path().join(directory)).unwrap();
        }
        symlink("../shared/l", root.path().join("packages/l")).unwrap();
        symlink("../shared/none", root.path().join("packages/broken")).unwrap();

        let found = directories(root.path(), "packages/*");
        assert_eq!(found, ["packages", "packages/a", "packages/l"]);
        let found = directories(root.path(), "packages/**");
        let expected = ["packages", "packages/a", "packages/a/sub", "packages/l"];
        assert_eq!(found, expected);
    }

    /// The operating system looks the name `pkg` up, so `apps/x` is not read.
    #[cfg(unix)]
    #[test]
    fn a_fixed_name_is_found_in_a_directory_that_cannot_be_listed() {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir().unwrap();
        let unlisted = root.path().join("apps/x");
        std::fs::create_dir_all(unlisted.join("pkg")).unwrap();
        std::fs::set_permissions(&unlisted, std::fs::Permissions::from_mode(0o311)).unwrap();
        // A root user can list the directory anyway.
        let is_listed = std::fs::read_dir(&unlisted).is_ok();

        let found = directories(root.path(), "apps/*/pkg");

        std::fs::set_permissions(&unlisted, std::fs::Permissions::from_mode(0o755)).unwrap();
        if !is_listed {
            assert_eq!(found, ["apps", "apps/x", "apps/x/pkg"]);
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_fixed_name_that_is_a_link_is_a_result_and_is_not_searched() {
        use std::os::unix::fs::symlink;
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("ext/in/p")).unwrap();
        std::fs::create_dir_all(root.path().join("apps/x")).unwrap();
        std::fs::create_dir_all(root.path().join("apps/y")).unwrap();
        symlink("../../ext/in", root.path().join("apps/x/lk")).unwrap();
        symlink("../../ext/none", root.path().join("apps/y/lk")).unwrap();

        let expected = ["apps", "apps/x", "apps/x/lk", "apps/y"];
        assert_eq!(directories(root.path(), "apps/*/lk"), expected);
        assert_eq!(directories(root.path(), "apps/*/lk/*"), expected);
        // Only a pattern with a name for the directories behind the link stops at it.
        for (pattern, stops_at_link) in [
            ("apps/*/lk", false),
            ("apps/*/*", false),
            ("apps/**", false),
            ("apps/*/lk/**", true),
            ("apps/*/lk/*", true),
            ("apps/*/l*/p", true),
            ("apps/**/p", true),
            ("ext/*/p", false),
        ] {
            let found = search(root.path(), pattern);
            assert_eq!(found.stops_at_link, stops_at_link, "{pattern}");
        }
    }

    #[test]
    fn a_fixed_name_node_modules_gives_nothing() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("apps/x/node_modules/m")).unwrap();

        let found = directories(root.path(), "apps/*/node_modules/*");

        assert_eq!(found, ["apps", "apps/x"]);
    }
}
