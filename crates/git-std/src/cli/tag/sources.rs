//! The files of a release commit that `version_files` names.

use super::{
    links::{Target, Tree, is_regular},
    snapshot::{configured_path, package_path, source_content},
    types::refuse,
};
use crate::config::{ProjectConfig, VersionFileConfig, expand_braces, is_glob};
use anyhow::Result;

/// One path pattern of an entry, relative to the root of the tree.
pub(super) struct Source {
    pattern: glob::Pattern,
    /// The path, if the entry names one file and not a pattern.
    literal: Option<String>,
}

impl Source {
    /// Compare the pattern with the path as text. A single `*` stays within one name.
    pub fn matches(&self, path: &str) -> bool {
        let options = glob::MatchOptions {
            require_literal_separator: true,
            ..Default::default()
        };
        self.pattern.matches_with(path, options)
    }

    /// Whether a name other than `**` matches the link on the way to `name`.
    pub(super) fn goes_through(&self, link: &str, name: &str) -> bool {
        let options = glob::MatchOptions {
            require_literal_separator: true,
            ..Default::default()
        };
        let matches = |pattern: &str, path: &str| {
            glob::Pattern::new(pattern).is_ok_and(|part| part.matches_with(path, options))
        };
        // Split where the pattern crosses the link. A ** cannot cross it by itself.
        let pattern = self.pattern.as_str();
        pattern.match_indices('/').any(|(index, _)| {
            let prefix = &pattern[..index];
            prefix.rsplit('/').next() != Some("**")
                && matches(prefix, link)
                && matches(&pattern[index + 1..], name)
        })
    }
}

/// Why a release cannot take its version from a configured path.
pub(super) enum Refused {
    /// The bump stops, or the tag command cannot know what the bump does.
    Always(String),
    /// The bump stops only if the pattern of the entry finds a version.
    WithVersion(String),
    /// A file behind a directory link that only some entries follow.
    BehindLink { link: String, name: String },
    /// Like `WithVersion`, for a file that the tree has only with another case, and
    /// its content.
    OtherCase(String, Vec<u8>),
}

impl Refused {
    /// A file that a bump reaches through a link: it does not write it.
    pub fn link(path: &str) -> Self {
        Self::WithVersion(format!("release source is not a regular file: {path}"))
    }
}

/// The sources of the root and of each package of `config`.
pub(super) fn configured(config: &ProjectConfig) -> Result<Vec<Source>> {
    let mut sources = Vec::new();
    add("", &config.version_files, &mut sources)?;
    for package in &config.packages {
        add(
            &package_path(&package.path)?,
            package.version_files.as_deref().unwrap_or(&[]),
            &mut sources,
        )?;
    }
    Ok(sources)
}

/// The patterns of one version file entry relative to the tree root.
pub(super) fn of_entry(prefix: &str, config: &VersionFileConfig) -> Result<Vec<Source>> {
    let mut sources = Vec::new();
    add(prefix, std::slice::from_ref(config), &mut sources)?;
    Ok(sources)
}

fn add(prefix: &str, configs: &[VersionFileConfig], sources: &mut Vec<Source>) -> Result<()> {
    let join = |prefix: &str, path: &str| match prefix {
        "" => path.to_string(),
        _ => format!("{prefix}/{path}"),
    };
    // A `[` in the path of a package is not a part of the pattern.
    let escaped = glob::Pattern::escape(prefix);
    for config in configs {
        configured_path(&config.path)?;
        for raw in expand_braces(&config.path) {
            let expanded = configured_path(&raw)?;
            let pattern = glob::Pattern::new(&join(&escaped, &expanded))
                .map_err(|e| refuse(format!("invalid version source glob: {e}")))?;
            // A final ** or separator selects no files. configured_path removes separators at the end.
            if is_glob(&config.path)
                && (raw.ends_with(std::path::is_separator)
                    || expanded.rsplit('/').next() == Some("**"))
            {
                continue;
            }
            let literal = (!is_glob(&config.path)).then(|| join(prefix, &expanded));
            sources.push(Source { pattern, literal });
        }
    }
    Ok(())
}

/// A configured file that the tree does not have under this path: the mode and
/// the object to read, and why the release cannot use it.
pub(super) type Indirect<'a> = (String, Option<(&'a str, &'a str)>, Refused);

/// The configured files that are reached through links, or are not there.
pub(super) fn indirect<'a>(tree: &Tree<'a>, sources: &[Source]) -> Result<Vec<Indirect<'a>>> {
    let mut found = Vec::new();
    let literals = sources
        .iter()
        .filter_map(|source| source.literal.as_deref());
    for path in literals {
        let entry = tree.entries.get(path);
        if entry.is_some_and(|(mode, _)| is_regular(mode)) {
            continue;
        }
        // The caller reads a link that the tree has under this path.
        let is_entry = entry.is_some();
        match tree.resolve(path)? {
            Target::File(mode, blob) if !is_entry => {
                found.push((path.to_string(), Some((mode, blob)), Refused::link(path)));
            }
            // As the bump, skip a missing file. On a file system that ignores
            // case, the bump finds another spelling.
            Target::Missing if !is_entry => {
                let folded = path.to_lowercase();
                let mut names = tree.entries.keys();
                let Some(other) = names.find(|name| name.to_lowercase() == folded) else {
                    continue;
                };
                let message =
                    format!("missing version source: {path} differs from {other} only in case");
                let refused = match tree.resolve(other)? {
                    Target::File(_, blob) => {
                        Refused::OtherCase(message, source_content(tree.root, path, blob)?)
                    }
                    Target::Missing => continue,
                    _ => Refused::Always(message),
                };
                found.push((path.to_string(), None, refused));
            }
            Target::File(..) | Target::Missing => {}
            Target::Outside if is_entry => {}
            // A bump stops, or this command cannot know what the bump finds.
            Target::Directory(_) | Target::Outside | Target::Submodule => {
                let message = format!("missing version source: {path}");
                found.push((path.to_string(), None, Refused::Always(message)));
            }
        }
    }
    // Keep all matching paths. Each entry decides whether it follows the link.
    let globs: Vec<_> = sources.iter().filter(|s| s.literal.is_none()).collect();
    // Each link costs a Git process.
    if globs.is_empty() {
        return Ok(found);
    }
    for (&link, &(mode, _)) in &tree.entries {
        if mode != "120000" {
            continue;
        }
        let Target::Directory(directory) = tree.resolve(link)? else {
            continue;
        };
        for (name, mode, blob) in tree.below(&directory) {
            let path = format!("{link}/{name}");
            if is_regular(mode) && globs.iter().any(|s| s.matches(&path)) {
                let refused = Refused::BehindLink {
                    link: link.to_owned(),
                    name: name.to_owned(),
                };
                found.push((path, Some((mode, blob)), refused));
            }
        }
    }
    Ok(found)
}
