//! Find files by path pattern. Unlike `glob`, wildcards neither match nor enter
//! `node_modules`, never match `.` or `..`, and `**` skips directory links.

use glob::{MatchOptions, Pattern, PatternError};
use std::path::{Component, Path, PathBuf};

enum Name<'a> {
    Fixed(&'a str),
    Wildcard(Pattern),
    Recursive,
}

impl Name<'_> {
    fn matches_entry(&self, name: &str) -> bool {
        match self {
            Self::Fixed(expected) => *expected == name,
            Self::Wildcard(pattern) => {
                name != "node_modules"
                    && pattern.matches_with(
                        name,
                        MatchOptions {
                            case_sensitive: true,
                            require_literal_separator: true,
                            require_literal_leading_dot: false,
                        },
                    )
            }
            Self::Recursive => false,
        }
    }
}

fn parse(pattern: &str) -> Result<Vec<Name<'_>>, PatternError> {
    let mut names = Vec::new();
    for part in pattern.split(std::path::is_separator) {
        match part {
            "" | "." => continue,
            "**" if matches!(names.last(), Some(Name::Recursive)) => continue,
            "**" => names.push(Name::Recursive),
            _ if part.contains(['*', '?', '[']) => names.push(Name::Wildcard(Pattern::new(part)?)),
            _ => names.push(Name::Fixed(part)),
        }
    }
    Ok(names)
}

/// Return sorted, unique paths relative to the search root.
/// Only a name without a wildcard matches `node_modules`. Only `**` skips directory links.
pub(crate) fn search(root: &Path, pattern: &str) -> Result<Vec<PathBuf>, PatternError> {
    // Report syntax errors at their position in the complete pattern.
    Pattern::new(pattern)?;
    let path = Path::new(pattern);
    let anchor: PathBuf = path
        .components()
        .take_while(|part| matches!(part, Component::Prefix(_) | Component::RootDir))
        .collect();
    let names = parse(path.strip_prefix(&anchor).unwrap().to_str().unwrap())?;
    if pattern.ends_with(std::path::is_separator) || matches!(names.last(), Some(Name::Recursive)) {
        return Ok(Vec::new());
    }
    let mut walk = Walk {
        root: if anchor.as_os_str().is_empty() {
            root
        } else {
            &anchor
        },
        pending: Vec::new(),
        found: Vec::new(),
    };
    walk.accept(PathBuf::new(), &names);
    while let Some((directory, remaining)) = walk.pending.pop() {
        walk.visit(&directory, remaining);
    }
    if !anchor.as_os_str().is_empty() {
        walk.found = walk
            .found
            .into_iter()
            .filter_map(|file| {
                anchor
                    .join(file)
                    .strip_prefix(root)
                    .ok()
                    .map(Path::to_owned)
            })
            .collect();
    }
    walk.found.sort();
    walk.found.dedup();
    Ok(walk.found)
}

struct Walk<'a> {
    root: &'a Path,
    pending: Vec<(PathBuf, &'a [Name<'a>])>,
    found: Vec<PathBuf>,
}

impl<'a> Walk<'a> {
    fn accept(&mut self, path: PathBuf, remaining: &'a [Name<'a>]) {
        let target = self.root.join(&path);
        if remaining.is_empty() {
            if target.is_file() {
                self.found.push(path);
            }
        } else if target.is_dir() {
            self.pending.push((path, remaining));
        }
    }

    fn visit(&mut self, directory: &Path, names: &'a [Name<'a>]) {
        if let Name::Fixed(name) = names[0] {
            let path = directory.join(name);
            if self.root.join(&path).symlink_metadata().is_ok() {
                self.accept(path, &names[1..]);
            }
            return;
        }

        let Ok(entries) = std::fs::read_dir(self.root.join(directory)) else {
            return;
        };
        let is_recursive = matches!(names[0], Name::Recursive);
        let current = if is_recursive { &names[1..] } else { names };
        for entry in entries.flatten() {
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            let path = directory.join(&name);
            // The entry type excludes links to directories.
            if is_recursive
                && name != "node_modules"
                && entry.file_type().is_ok_and(|kind| kind.is_dir())
            {
                self.pending.push((path.clone(), names));
            }
            // A name without a wildcard directly after ** must match the listed spelling.
            if let Some((next, rest)) = current.split_first()
                && next.matches_entry(&name)
            {
                self.accept(path, rest);
            }
        }
    }
}
