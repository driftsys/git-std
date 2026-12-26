//! The commits in the history of many tags.

use std::path::Path;

use super::cmd::{GitError, git_with_input};

/// A commit with the facts that the changelog needs.
pub struct Commit {
    pub id: String,
    pub parents: Vec<String>,
    /// The author date as `YYYY-MM-DD`, as from [`super::commit_date`].
    pub date: String,
    pub message: String,
}

/// The commits in the history of `ids`. Each one comes before its parents.
pub fn history(dir: &Path, ids: &[&str]) -> Result<Vec<Commit>, GitError> {
    if ids.is_empty() {
        // Git would read the history of `HEAD`.
        return Ok(Vec::new());
    }
    // The names can be too long for a command line.
    let format = "--format=%H%x00%P%x00%ai%x00%B%x00";
    let log = ["log", "--no-show-signature", "--topo-order", format];
    let args = [&log[..], &["--stdin", "--"]].concat();
    let output = git_with_input(dir, &args, &(ids.join("\n") + "\n"))?;
    let fields: Vec<&str> = output.split('\0').collect();
    let (commits, _) = fields.as_chunks();
    let commits = commits.iter().map(|[id, parents, date, message]| Commit {
        id: id.trim().to_string(),
        parents: parents.split_whitespace().map(String::from).collect(),
        date: date.chars().take(10).collect(),
        message: message.trim().to_string(),
    });
    Ok(commits.collect())
}
