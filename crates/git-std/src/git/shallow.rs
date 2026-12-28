//! Check the commit range against the shallow boundaries recorded by Git.

mod graph;
#[cfg(test)]
mod tests;

use graph::{Graph, check, graph, visible_history, whole};
use std::path::Path;

use super::{
    GitError,
    cmd::{git, git_with_input},
};

/// Shallow boundaries shared by all ranges of a command.
pub(crate) struct Shallow(Graph);

impl Shallow {
    /// Resolve the file through Git so linked worktrees use the common boundary.
    pub(crate) fn read(dir: &Path) -> Result<Self, GitError> {
        let path = dir.join(git(dir, &["rev-parse", "--git-path", "shallow"])?);
        match std::fs::read_to_string(&path) {
            Ok(text) if text.is_empty() => Ok(Self(Graph::new())),
            Ok(text) => {
                let objects = super::cmd::git_batch(dir, &text)?;
                Ok(Self(boundaries(&objects)?))
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self(Graph::new())),
            Err(error) => Err(GitError {
                message: format!("cannot read {}: {error}", path.display()),
            }),
        }
    }

    /// Whether Git has recorded no boundaries.
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// A range is complete if the clone shows the commits that a full clone shows.
    /// A boundary commit of the walk may hide only parents that are in the visible
    /// history of an excluded revision and of the tip. A boundary commit of the
    /// excluded history may not hide a commit of the walk. Every commit of the walk
    /// must descend from each boundary commit of the excluded history that hides a
    /// parent outside that history.
    pub(crate) fn is_complete(
        &self,
        dir: &Path,
        tip: &str,
        excluded: &[&str],
        filtered: bool,
        release: Option<&str>,
    ) -> Result<bool, GitError> {
        if self.is_empty() {
            return Ok(true);
        }
        let mut args = vec!["rev-list", "--parents", tip];
        if !excluded.is_empty() {
            args.push("--not");
            args.extend_from_slice(excluded);
        }
        args.push("--");
        let walk = graph(&git(dir, &args)?);
        let excluded = if excluded.is_empty() {
            Graph::new()
        } else {
            graph(&git(
                dir,
                &[&["rev-list", "--parents"][..], excluded, &["--"]].concat(),
            )?)
        };
        let mut history = visible_history(&walk, &excluded, tip);
        let full_tip;
        if release.is_some_and(|tag| !history.contains(tag)) {
            full_tip = graph(&git(dir, &["rev-list", "--parents", tip, "--"])?);
            history = full_tip.keys().map(String::as_str).collect();
        }
        Ok(check(&walk, &excluded, &self.0, &history, filtered, release).is_ok())
    }

    /// Check HEAD and all selected release commits without exclusions.
    pub(crate) fn is_full_history_complete(
        &self,
        dir: &Path,
        ids: &[&str],
    ) -> Result<bool, GitError> {
        if self.is_empty() {
            return Ok(true);
        }
        // The release IDs can exceed the command line limit.
        let range = git_with_input(dir, &["rev-list", "HEAD", "--stdin", "--"], &ids.join("\n"))?;
        Ok(whole(range.lines(), &self.0))
    }
}

fn boundaries(mut bytes: &[u8]) -> Result<Graph, GitError> {
    let invalid = || GitError {
        message: "invalid response from git cat-file --batch".into(),
    };
    let mut result = Graph::new();
    while !bytes.is_empty() {
        let end = bytes.iter().position(|&b| b == b'\n').ok_or_else(invalid)?;
        let header = std::str::from_utf8(&bytes[..end]).map_err(|_| invalid())?;
        bytes = &bytes[end + 1..];
        let fields = header.split_ascii_whitespace().collect::<Vec<_>>();
        let (id, size) = match fields.as_slice() {
            [_, "missing"] => continue,
            [id, "commit", size] => (*id, size.parse::<usize>().map_err(|_| invalid())?),
            _ => return Err(invalid()),
        };
        // Object sizes count bytes, including any non-UTF-8 message.
        let (body, rest) = bytes.split_at_checked(size).ok_or_else(invalid)?;
        bytes = rest.strip_prefix(b"\n").ok_or_else(invalid)?;
        let parents: Vec<_> = parents(&String::from_utf8_lossy(body))
            .map(String::from)
            .collect();
        if !parents.is_empty() {
            result.insert(id.into(), parents);
        }
    }
    Ok(result)
}

fn parents(commit: &str) -> impl Iterator<Item = &str> {
    commit
        .lines()
        .take_while(|line| !line.is_empty())
        .filter_map(|line| line.strip_prefix("parent "))
}

#[cfg(test)]
mod parent_tests {
    use super::parents;

    #[test]
    fn reads_all_merge_parents_only_from_headers() {
        let commit =
            "tree abc\nparent one\nparent two\ngpgsig signature\n parent extra\n\nparent body";
        assert_eq!(parents(commit).collect::<Vec<_>>(), ["one", "two"]);
    }

    #[test]
    fn a_root_has_no_parents() {
        assert_eq!(parents("tree abc\n\nparent body").next(), None);
    }
}
