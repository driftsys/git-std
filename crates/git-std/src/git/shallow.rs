//! Check the commit range against the shallow boundaries recorded by Git.

use std::collections::HashSet;
use std::path::Path;

use super::{
    GitError,
    cmd::{git, git_with_input},
};

/// Shallow boundaries shared by all ranges of a command.
pub(crate) struct Shallow(HashSet<String>);

impl Shallow {
    /// Resolve the file through Git so linked worktrees use the common boundary.
    pub(crate) fn read(dir: &Path) -> Result<Self, GitError> {
        let path = dir.join(git(dir, &["rev-parse", "--git-path", "shallow"])?);
        match std::fs::read_to_string(&path) {
            Ok(text) => Ok(Self(text.lines().map(String::from).collect())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self(HashSet::new())),
            Err(error) => Err(GitError {
                message: format!("cannot read {}: {error}", path.display()),
            }),
        }
    }

    /// Whether Git has recorded no boundaries.
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// A range is complete if every real parent of each shallow boundary in
    /// the range is in the range or in the history of an excluded revision.
    pub(crate) fn is_complete(
        &self,
        dir: &Path,
        tip: &str,
        excluded: &[&str],
    ) -> Result<bool, GitError> {
        if self.is_empty() {
            return Ok(true);
        }
        let range = git(
            dir,
            &[&["rev-list", tip, "--not"][..], excluded, &["--"]].concat(),
        )?;
        self.check_boundaries(dir, &range, excluded)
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
        self.check_boundaries(dir, &range, &[])
    }

    fn check_boundaries(
        &self,
        dir: &Path,
        range: &str,
        excluded: &[&str],
    ) -> Result<bool, GitError> {
        let commits: HashSet<_> = range.lines().collect();
        for oid in self.0.iter().filter(|oid| commits.contains(oid.as_str())) {
            // A walk hides the parents of a shallow commit, but its object retains them.
            let commit = git(dir, &["cat-file", "-p", oid])?;
            for parent in parents(&commit) {
                if commits.contains(parent) {
                    continue;
                }
                let args = [
                    &["rev-list", "--max-count=1", parent, "--not"][..],
                    excluded,
                    &["--"],
                ]
                .concat();
                if !git(dir, &args).is_ok_and(|output| output.is_empty()) {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }
}

fn parents(commit: &str) -> impl Iterator<Item = &str> {
    commit
        .lines()
        .take_while(|line| !line.is_empty())
        .filter_map(|line| line.strip_prefix("parent "))
}

#[cfg(test)]
mod tests {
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
