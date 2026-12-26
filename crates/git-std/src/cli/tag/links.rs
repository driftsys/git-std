//! The tree of a release commit, and the symbolic links in it.

use crate::git::release_refs as git;
use anyhow::Result;
use std::{
    collections::{BTreeMap, VecDeque},
    path::Path,
};

/// The number of links that Linux follows in one path.
const MAX_LINKS: usize = 40;

pub(super) fn is_regular(mode: &str) -> bool {
    mode == "100644" || mode == "100755"
}

/// What a path of the tree leads to, as the file system would resolve it.
pub(super) enum Target<'a> {
    /// The mode and the object of a regular file.
    File(&'a str, &'a str),
    Directory(String),
    /// Nothing: also a circle of links, and a link whose target is not UTF-8.
    Missing,
    /// A place outside the tree, which can have any content.
    Outside,
    Submodule,
}

/// The entries of a tree, by path, with their mode and object.
pub(super) struct Tree<'a> {
    pub root: &'a Path,
    pub entries: BTreeMap<&'a str, (&'a str, &'a str)>,
}

impl<'a> Tree<'a> {
    /// The entries below the directory `path`, with their path relative to it.
    pub fn below(&self, path: &str) -> impl Iterator<Item = (&str, &'a str, &'a str)> {
        let prefix = match path {
            "" => String::new(),
            _ => format!("{path}/"),
        };
        let entries = self.entries.iter();
        entries.filter_map(move |(name, (mode, blob))| {
            Some((name.strip_prefix(&prefix)?, *mode, *blob))
        })
    }

    pub fn resolve(&self, path: &str) -> Result<Target<'a>> {
        let mut pending: VecDeque<String> = path.split('/').map(str::to_string).collect();
        let mut done: Vec<String> = Vec::new();
        let mut links = 0;
        while let Some(part) = pending.pop_front() {
            match part.as_str() {
                "" | "." => continue,
                ".." => {
                    let directory = done.join("/");
                    if done.pop().is_none() {
                        return Ok(Target::Outside);
                    }
                    if self.below(&directory).next().is_none() {
                        return Ok(Target::Missing);
                    }
                    continue;
                }
                _ => done.push(part),
            }
            let Some(&(mode, blob)) = self.entries.get(done.join("/").as_str()) else {
                continue;
            };
            if mode == "160000" {
                return Ok(Target::Submodule);
            }
            if is_regular(mode) {
                let is_last = pending.iter().all(|part| part.is_empty() || part == ".");
                return Ok(match is_last {
                    true => Target::File(mode, blob),
                    false => Target::Missing,
                });
            }
            links += 1;
            let content = git::bytes(self.root, &["cat-file", "blob", blob])?;
            let Ok(link) = String::from_utf8(content) else {
                return Ok(Target::Missing);
            };
            if links > MAX_LINKS {
                return Ok(Target::Missing);
            }
            if link.starts_with('/') {
                return Ok(Target::Outside);
            }
            done.pop();
            for part in link.rsplit('/') {
                pending.push_front(part.to_string());
            }
        }
        let directory = done.join("/");
        let is_empty = self.below(&directory).next().is_none();
        Ok(match is_empty {
            true => Target::Missing,
            false => Target::Directory(directory),
        })
    }
}
