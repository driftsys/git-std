//! The directories in which a `package.json` that is not valid does not stop the bump,
//! because npm 11 does not read it or possibly does not read it.

use std::path::{Component, Path};

use glob::{MatchOptions, Pattern};
use serde_json::Value;

/// The options for an entry with `!`. It also matches hidden names.
const EXCLUSION: MatchOptions = MatchOptions {
    case_sensitive: false,
    require_literal_separator: true,
    require_literal_leading_dot: false,
};

/// The options for another entry.
const MEMBER: MatchOptions = MatchOptions {
    require_literal_leading_dot: true,
    ..EXCLUSION
};

/// Whether npm ignores the `package.json` in `directory`, which `entry` of the list
/// `entries` matches here: it is below `node_modules` or outside of the root, a wildcard
/// matched a hidden name, or an entry with `!` excludes it, at any position in the list.
///
/// This is also true for some directories that npm reads: if a later entry includes the
/// directory again, if the meaning of an entry with `!` is not clear, or if an entry leads
/// out of the root.
pub(super) fn is_ignored(entries: &[Value], entry: &str, directory: &str) -> bool {
    let manifest = manifest_in(directory);
    let is_match = |pattern: &str, options| {
        Pattern::new(&manifest_in(pattern))
            .is_ok_and(|pattern| pattern.matches_with(&manifest, options))
    };
    let excludes = |pattern: &str| {
        // The `glob` crate reads these in another way than npm.
        let is_unclear = pattern.contains(['(', '[', '{', '\\'])
            || pattern.contains("..")
            || Pattern::new(pattern).is_err();
        is_unclear || is_match(pattern, EXCLUSION)
    };
    let mut names = manifest.split('/');
    names.any(|name| ["node_modules", ".."].contains(&name))
        || !is_match(entry, MEMBER)
        || entries
            .iter()
            .filter_map(|entry| entry.as_str()?.strip_prefix('!'))
            .any(excludes)
}

/// The path of the `package.json` in `directory`, with `/` and without `.`. In a pattern,
/// `x/**` then matches `x` too, as in npm.
fn manifest_in(directory: &str) -> String {
    let mut path = String::new();
    for part in Path::new(directory).components() {
        if matches!(part, Component::Normal(_) | Component::ParentDir) {
            path += &part.as_os_str().to_string_lossy();
            path.push('/');
        }
    }
    path + "package.json"
}

#[cfg(test)]
mod tests {
    use super::is_ignored;

    #[test]
    fn a_wildcard_does_not_give_a_directory_outside_of_the_root() {
        assert!(is_ignored(&[], ".*/*", "../other"));
        assert!(!is_ignored(&[], ".*/*", ".a/other"));
    }
}
