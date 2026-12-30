//! The members of a Deno workspace, with the rules of Deno 2.9.8.
//! Path entries for missing directories and files are ignored.

use std::path::{Path, PathBuf};

use glob::{MatchOptions, Pattern};
use serde_json::Value;

use super::PackageConfig;
use super::cargo_workspace::without_dots;
use super::manifest::ManifestReader;

/// The options with which Deno matches a pattern.
const OPTIONS: MatchOptions = MatchOptions {
    case_sensitive: false,
    require_literal_separator: true,
    require_literal_leading_dot: true,
};

/// The name of the Deno manifest in `root`.
pub(super) fn root_manifest(root: &Path) -> Option<&'static str> {
    let mut names = ["deno.json", "deno.jsonc"].into_iter();
    names.find(|name| root.join(name).is_file())
}

/// The packages of the `workspace` list in the `deno.json` or `deno.jsonc` of `root`.
///
/// `None` if there is no such file, if it cannot be read or parsed, if it has no such list,
/// or if the list is empty or has an entry that is not a string. Another list can give no
/// package. A path entry gives a package only if its directory exists.
pub(super) fn members(root: &Path, manifests: &mut ManifestReader) -> Option<Vec<PackageConfig>> {
    let manifest = manifests.json(&root.join(root_manifest(root)?))?;
    let workspace = manifest.get("workspace")?;
    let entries = workspace.as_array();
    let entries = entries.or_else(|| workspace.get("members")?.as_array())?;
    let entries: Vec<&str> = entries.iter().map(Value::as_str).collect::<Option<_>>()?;
    if entries.is_empty() {
        return None;
    }

    let has_vendor = manifest.get("vendor").and_then(Value::as_bool) == Some(true);
    let excluded = entries.iter().filter_map(|entry| entry.strip_prefix('!'));
    let (patterns, paths): (Vec<&str>, Vec<&str>) = excluded.partition(|e| has_wildcard(e));
    let patterns: Vec<_> = patterns
        .into_iter()
        .filter_map(MemberPattern::new)
        .collect();
    let paths: Vec<PathBuf> = paths.iter().map(|e| without_dots(Path::new(e))).collect();
    let is_excluded = |dir: &str| {
        paths.iter().any(|path| path == Path::new(dir)) || patterns.iter().any(|p| p.matches(dir))
    };

    let mut packages = Vec::new();
    for entry in entries.iter().filter(|entry| !entry.starts_with('!')) {
        if !has_wildcard(entry) {
            if root.join(entry).is_dir() {
                packages.push(package(root, entry, manifests));
            }
        } else if let Some(pattern) = MemberPattern::new(entry) {
            let mut directories = Vec::new();
            walk(
                root,
                &pattern.base,
                pattern.depth,
                has_vendor,
                &mut directories,
            );
            directories.retain(|dir| pattern.matches(dir) && has_manifest(root, dir));
            directories.retain(|dir| !is_excluded(dir));
            directories.sort();
            packages.extend(directories.iter().map(|dir| package(root, dir, manifests)));
        }
    }
    Some(packages)
}

/// The package in `path`. A `package.json` does not give its name.
fn package(root: &Path, path: &str, manifests: &mut ManifestReader) -> PackageConfig {
    let directory = root.join(path);
    let name = ["deno.json", "deno.jsonc"]
        .iter()
        .find_map(|file| manifests.json_name(&directory.join(file)));
    let directory_name = || Path::new(path).file_name()?.to_str();
    PackageConfig {
        name: name.unwrap_or_else(|| directory_name().unwrap_or(path).to_string()),
        path: path.to_string(),
        ..Default::default()
    }
}

fn has_manifest(root: &Path, directory: &str) -> bool {
    ["deno.json", "deno.jsonc", "package.json"]
        .iter()
        .any(|file| root.join(directory).join(file).is_file())
}

fn has_wildcard(text: &str) -> bool {
    text.contains(['*', '?'])
}

/// An entry with a wildcard, without the `!` of an exclusion.
struct MemberPattern {
    /// The directory before the first wildcard.
    base: String,
    /// The number of levels below `base` that can match.
    depth: usize,
    /// Matches the `deno.json` of a directory, so that `x/**` matches `x` too.
    manifest: Pattern,
}

impl MemberPattern {
    /// `None` if the entry matches nothing. Deno escapes `[` and `]` in a way that does
    /// not match the directory of this name.
    fn new(entry: &str) -> Option<Self> {
        if entry.contains(['[', ']']) {
            return None;
        }
        let entry = entry.strip_prefix("./").unwrap_or(entry);
        let entry = entry.strip_suffix('/').unwrap_or(entry);
        let parts: Vec<&str> = entry.split('/').collect();
        let first_wildcard = parts.iter().position(|part| has_wildcard(part))?;
        let (base, below) = parts.split_at(first_wildcard);
        let base: Vec<&str> = base
            .iter()
            .copied()
            .filter(|p| !["", "."].contains(p))
            .collect();
        if base.contains(&"..") {
            return None;
        }
        let manifest = [&base, below, &["deno.json"]].concat().join("/");
        Some(Self {
            base: base.join("/"),
            depth: if below.contains(&"**") {
                usize::MAX
            } else {
                below.len()
            },
            manifest: Pattern::new(&manifest).ok()?,
        })
    }

    fn matches(&self, directory: &str) -> bool {
        self.manifest
            .matches_with(&format!("{directory}/deno.json"), OPTIONS)
    }
}

/// Add `directory`, except the root, and the directories down to `depth` levels below it.
///
/// As in Deno, the walk does not enter a link, `node_modules`, `.git` or, with `has_vendor`,
/// the directory `vendor` in the root.
fn walk(root: &Path, directory: &str, depth: usize, has_vendor: bool, found: &mut Vec<String>) {
    let prefix = if directory.is_empty() {
        String::new()
    } else {
        found.push(directory.to_string());
        format!("{directory}/")
    };
    if depth == 0 {
        return;
    }
    let children = std::fs::read_dir(root.join(directory));
    for child in children.into_iter().flatten().flatten() {
        let name = child.file_name();
        let Some(name) = name.to_str() else { continue };
        let path = format!("{prefix}{name}");
        let is_skipped = ["node_modules", ".git"]
            .iter()
            .any(|n| n.eq_ignore_ascii_case(name))
            || has_vendor && path == "vendor";
        // This type is the one of a link itself.
        if !is_skipped && child.file_type().is_ok_and(|kind| kind.is_dir()) {
            walk(root, &path, depth - 1, has_vendor, found);
        }
    }
}
