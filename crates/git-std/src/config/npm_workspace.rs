//! The members of an npm workspace: the directories that both npm 11 and yarn 4 list, with
//! the exceptions that `docs/SPEC.md` names.

use std::io;
use std::path::Path;

use glob::{MatchOptions, Pattern};

use super::PackageConfig;
use super::manifest::ManifestReader;
use super::npm_search;
use super::version_files::expand_braces;
use super::workspace::expand_glob;

/// The options for an exclusion. It also matches hidden names, and names in another letter
/// case, as npm does on macOS and Windows.
const EXCLUSION: MatchOptions = MatchOptions {
    case_sensitive: false,
    require_literal_separator: true,
    require_literal_leading_dot: false,
};

/// The options for another entry, and for the comparison of two entries.
const MEMBER: MatchOptions = MatchOptions {
    case_sensitive: true,
    require_literal_separator: true,
    require_literal_leading_dot: true,
};

/// The options for a directory that a pattern with a wildcard can give. It also matches
/// hidden names: such a directory is not a member if only a wildcard matches the hidden
/// name, but its package is a commit scope.
const CANDIDATE: MatchOptions = MatchOptions {
    case_sensitive: true,
    require_literal_separator: true,
    require_literal_leading_dot: false,
};

pub(super) const WILDCARDS: [char; 3] = ['*', '?', '['];

/// The directories of the `workspaces` list in a `package.json`.
struct Workspace {
    members: Vec<String>,
    /// The directories that an entry matches here, but that are not members: only a wildcard
    /// matches a hidden name, an exclusion matches them, or they are links that an entry
    /// with a wildcard finds. Another entry can give the same directory as a member. A
    /// directory below `node_modules` is not here.
    ignored: Vec<String>,
    exclusions: Vec<Entry>,
    /// Whether an entry that is not an exclusion has the name `node_modules`.
    names_node_modules: bool,
    /// Whether the search for an entry stopped at a link to a directory before the last
    /// name of the entry.
    stops_at_link: bool,
}

/// Whether the list in `root` matches packages that are not members, has an entry with the
/// name `node_modules`, or has an entry whose search stopped at a link to a directory before
/// its last name. If it gives no member, the bump stops.
pub(super) fn has_unused_entry(root: &Path) -> bool {
    let manifests = &mut ManifestReader::default();
    let workspace = Workspace::read(root, manifests);
    workspace.is_some_and(|w| {
        w.names_node_modules || w.stops_at_link || !packages(root, w.ignored, manifests).is_empty()
    })
}

/// The members of the workspace in `root`. One whose `package.json` has no name gives no
/// package.
///
/// `None` if there is no list of members, or if it has an entry that is not a string.
pub(super) fn members(root: &Path, manifests: &mut ManifestReader) -> Option<Vec<PackageConfig>> {
    let workspace = Workspace::read(root, manifests)?;
    Some(packages(root, workspace.members, manifests))
}

/// The packages in the directories that an entry matches here, but that are not members.
pub(super) fn ignored(root: &Path) -> Vec<PackageConfig> {
    let manifests = &mut ManifestReader::default();
    let workspace = Workspace::read(root, manifests);
    workspace.map_or_else(Vec::new, |w| packages(root, w.ignored, manifests))
}

/// Remove the npm packages that an exclusion of the workspace in `root` matches. Other
/// packages stay.
pub(super) fn remove_excluded(root: &Path, packages: &mut Vec<PackageConfig>) {
    let Some(workspace) = Workspace::read(root, &mut ManifestReader::default()) else {
        return;
    };
    packages.retain(|package| {
        let mut exclusions = workspace.exclusions.iter();
        let is_excluded = exclusions
            .any(|e| e.excludes(&package.path, false) || e.stops_search("", &package.path));
        !is_excluded || !root.join(&package.path).join("package.json").exists()
    });
}

fn packages(
    root: &Path,
    directories: Vec<String>,
    manifests: &mut ManifestReader,
) -> Vec<PackageConfig> {
    let package = |path: String| {
        let name = manifests.json_name(&root.join(&path).join("package.json"))?;
        Some(PackageConfig {
            name,
            path,
            ..Default::default()
        })
    };
    directories.into_iter().filter_map(package).collect()
}

/// The path that an entry of `workspaces` has for npm, and whether the entry is an exclusion.
pub(crate) fn split_entry(entry: &str) -> (&str, bool) {
    let path = entry.trim_start_matches('!');
    let is_exclusion = (entry.len() - path.len()) % 2 == 1;
    let path = path.strip_prefix("./").unwrap_or(path);
    (path.trim_start_matches('/'), is_exclusion)
}

impl Workspace {
    fn read(root: &Path, manifests: &mut ManifestReader) -> Option<Self> {
        let manifest = root.join("package.json");
        let json = manifests.json(&manifest)?;
        let workspaces = json.get("workspaces")?;
        let entries = workspaces.get("packages").unwrap_or(workspaces);

        let mut included: Vec<Entry> = Vec::new();
        let mut is_search_from_root = false;
        let mut exclusions: Vec<Entry> = Vec::new();
        for text in entries.as_array()? {
            let text = text.as_str()?;
            let (path, is_exclusion) = split_entry(text);
            let Some(entry) = Entry::new(path, is_exclusion) else {
                manifests.refuse(&manifest, unsupported(text));
                continue;
            };
            if is_exclusion {
                exclusions.push(entry);
                continue;
            }
            // For npm, this entry cancels the earlier exclusions that match its text. The
            // exclusion after a canceled one is not compared.
            let mut is_after_canceled = false;
            for exclusion in exclusions.iter_mut().filter(|e| !e.is_canceled) {
                exclusion.is_canceled = !is_after_canceled && exclusion.matches_text(&entry);
                is_after_canceled = exclusion.is_canceled;
            }
            // For yarn, an entry with `/` at its start is not in the repository.
            is_search_from_root |= !text.starts_with('/')
                && entry
                    .directories
                    .iter()
                    .any(|pattern| search_start(pattern) == Some(""));
            included.push(entry);
        }

        let mut workspace = Self {
            members: Vec::new(),
            ignored: Vec::new(),
            exclusions,
            // The file system is not read: the result must not depend on `npm install`.
            names_node_modules: included.iter().any(|entry| {
                let mut names = entry.directories.iter().flat_map(|p| p.split('/'));
                names.any(|name| name == "node_modules")
            }),
            stops_at_link: false,
        };
        for entry in &included {
            let mut exclusions = workspace.exclusions.iter();
            let is_removed = exclusions.any(|e| !e.is_canceled && e.matches_text(entry));
            workspace.expand(root, entry, is_removed, is_search_from_root);
        }
        Some(workspace)
    }

    fn expand(&mut self, root: &Path, entry: &Entry, is_removed: bool, is_search_from_root: bool) {
        for pattern in &entry.directories {
            // yarn does one search for all entries if one of them needs it in the root.
            let start =
                search_start(pattern).map(|start| if is_search_from_root { "" } else { start });
            // Without a search, yarn compares the exclusions with the text of the entry.
            let has_slash = start.is_none() && entry.text.ends_with('/');
            let paths = if pattern.contains(WILDCARDS) {
                let found = npm_search::search(root, pattern);
                self.stops_at_link |= found.stops_at_link;
                let mut found = found.directories;
                found.retain(|path| is_match(pattern, path, CANDIDATE));
                found
            } else {
                // Without a wildcard, this only checks that the directory exists.
                expand_glob(root, pattern)
            };
            for path in paths {
                // Nothing below `node_modules` is a member, and it gives no commit scope.
                if path
                    .split(std::path::is_separator)
                    .any(|name| name == "node_modules")
                {
                    continue;
                }
                // A link that an entry with a wildcard finds is no member, but its name is a
                // commit scope.
                let is_link = pattern.contains(WILDCARDS)
                    && root
                        .join(&path)
                        .symlink_metadata()
                        .is_ok_and(|kind| kind.is_symlink());
                let is_member = !is_removed
                    && !is_link
                    && is_match(pattern, &path, MEMBER)
                    && !self.exclusions.iter().any(|e| {
                        e.excludes(&path, has_slash && e.is_canceled)
                            || start.is_some_and(|start| e.stops_search(start, &path))
                    });
                let directories = if is_member {
                    &mut self.members
                } else {
                    &mut self.ignored
                };
                directories.push(path);
            }
        }
    }
}

fn unsupported(entry: &str) -> io::Error {
    io::Error::other(format!(
        "the entry '{entry}' of workspaces has a pattern that git-std does not support \
         (list the packages in [[packages]])"
    ))
}

/// An entry of `workspaces`, without `!`.
struct Entry {
    text: String,
    /// The patterns of `text`, one for each alternative in braces.
    texts: Vec<String>,
    /// The same patterns without `.`, `..` after a name, and repeated `/`.
    directories: Vec<String>,
    /// The ones that stop the search of yarn, if this is an exclusion.
    stops: Vec<String>,
    /// Whether this exclusion has no effect for npm, because of a later entry.
    is_canceled: bool,
}

impl Entry {
    /// `None` if the `glob` crate would not read the entry as npm does.
    fn new(text: &str, is_exclusion: bool) -> Option<Self> {
        // npm reads this as `/` in an entry that is not an exclusion.
        let slashes = text.replace('\\', "/");
        let has_group = ["?(", "*(", "+(", "@(", "!("]
            .iter()
            .any(|start| text.contains(start));
        // For npm, an exclusion with this end matches nothing.
        let is_unclear = is_exclusion && (text.ends_with("/.") || slashes != text);
        if has_group || is_unclear || !has_simple_braces(text) {
            return None;
        }
        let texts: Vec<_> = expand_braces(&slashes)
            .iter()
            .map(|text| translate(text))
            .collect::<Option<_>>()?;
        let directories: Vec<String> = texts
            .iter()
            .map(|text| normalize(text))
            .collect::<Option<_>>()?;
        let has_wildcard_at_end = |pattern: &str| {
            let last_name = pattern.rsplit('/').next();
            last_name.is_some_and(|name| name.contains(WILDCARDS))
        };
        let mut stops = directories.clone();
        // yarn compares the text of the exclusion, and no directory has `.` or `..` in its path.
        let is_plain = !text.ends_with('/') && !text.split('/').any(|n| n == "." || n == "..");
        stops.retain(|pattern| is_plain && !has_wildcard_at_end(pattern));
        Some(Self {
            text: text.to_string(),
            texts,
            directories,
            stops,
            is_canceled: false,
        })
    }

    /// Whether this exclusion matches the text of `entry`, as npm compares them.
    fn matches_text(&self, entry: &Entry) -> bool {
        let has_slash = entry.text.ends_with('/');
        self.texts.iter().any(|text| {
            let compared = match text.ends_with('/') {
                true if !has_slash => return false,
                true => &entry.text,
                false => entry.text.trim_end_matches('/'),
            };
            Pattern::new(text).is_ok_and(|pattern| pattern.matches_with(compared, MEMBER))
        })
    }

    /// Whether this exclusion matches `directory`, which can have a `/` at its end.
    fn excludes(&self, directory: &str, has_slash: bool) -> bool {
        self.directories
            .iter()
            .filter(|pattern| {
                !has_slash || self.text.ends_with('/') || pattern.ends_with(['*', ']'])
            })
            .any(|pattern| is_match(pattern, directory, EXCLUSION))
    }

    /// Whether a search of yarn from `start` does not reach `directory`, because this
    /// exclusion matches a directory between them.
    fn stops_search(&self, start: &str, directory: &str) -> bool {
        let directory = directory.replace(std::path::MAIN_SEPARATOR, "/");
        let mut parents = directory
            .match_indices('/')
            .map(|(end, _)| &directory[..end]);
        parents.any(|parent| {
            let mut stops = self.stops.iter();
            parent.len() > start.len() && stops.any(|pattern| is_match(pattern, parent, MEMBER))
        })
    }
}

/// The directory in which yarn starts to search for `pattern`: the part before the first name
/// with a wildcard. `None` if there is no wildcard, because yarn then does not search.
fn search_start(pattern: &str) -> Option<&str> {
    let wildcard = pattern.find(WILDCARDS)?;
    Some(
        pattern[..wildcard]
            .rsplit_once('/')
            .map_or("", |(start, _)| start),
    )
}

/// Whether the text has no `{` or `}`, or only groups such as `{a,b}`, not one in another.
fn has_simple_braces(text: &str) -> bool {
    let mut groups = text.split('{');
    let is_closed = |group: &str| {
        group
            .split_once('}')
            .is_some_and(|(names, rest)| names.contains(',') && !rest.contains('}'))
    };
    !text.contains("${")
        && groups.next().is_some_and(|start| !start.contains('}'))
        && groups.all(is_closed)
}

/// The pattern for the `glob` crate. In npm, `**` is `*` if it is only a part of a name.
fn translate(text: &str) -> Option<String> {
    let mut names = Vec::new();
    for name in text.split('/') {
        let mut name = name.replace("[^", "[!");
        if name != "**" {
            while name.contains("**") {
                name = name.replace("**", "*");
            }
        }
        // A class cannot contain a `/`. The `glob` crate does not know `[:alpha:]`.
        if name.contains("[:") || Pattern::new(&name).is_err() {
            return None;
        }
        names.push(name);
    }
    Some(names.join("/"))
}

/// `pattern` without empty names, `.`, and `..` after a name. `None` if `..` comes after a
/// wildcard.
fn normalize(pattern: &str) -> Option<String> {
    let mut names: Vec<&str> = Vec::new();
    for name in pattern.split('/') {
        match (name, names.last()) {
            ("" | ".", _) => {}
            ("..", Some(last)) if *last != ".." => {
                if last.contains(WILDCARDS) {
                    return None;
                }
                names.pop();
            }
            _ => names.push(name),
        }
    }
    Some(names.join("/"))
}

/// Whether `pattern` matches `directory`. `x/**` matches `x` too, as in npm.
fn is_match(pattern: &str, directory: &str, options: MatchOptions) -> bool {
    let manifest_in = |directory: &str| match directory {
        "" => "package.json".to_string(),
        _ => format!("{directory}/package.json"),
    };
    let directory = directory.replace(std::path::MAIN_SEPARATOR, "/");
    Pattern::new(&manifest_in(pattern))
        .is_ok_and(|pattern| pattern.matches_with(&manifest_in(&directory), options))
}
