//! The commits of each release in a history with branches.

use std::collections::HashMap;

use crate::git::Commit;

/// What the history says about a release.
pub(super) struct ReleaseCommits {
    /// The id and the message of each commit, in the order of the history.
    pub(super) commits: Vec<(String, String)>,
    /// The date of the commit with the tag.
    pub(super) date: String,
    /// The position of the newest older release in the history of this one.
    pub(super) previous: Option<usize>,
}

/// The commits of the releases at the commits `releases`, newest first. A commit belongs
/// to the oldest release that has it in its history, so to one only.
///
/// In `history`, each commit comes before its parents. It has all commits of `releases`.
pub(super) fn release_commits(history: &[Commit], releases: &[&str]) -> Vec<ReleaseCommits> {
    let positions: HashMap<&str, usize> = history
        .iter()
        .enumerate()
        .map(|(position, commit)| (commit.id.as_str(), position))
        .collect();
    // A shallow clone does not have all parents.
    let parents = |position: usize| {
        let ids = history[position].parents.iter();
        ids.filter_map(|id| positions.get(id.as_str()).copied())
    };

    let mut owners: Vec<Option<usize>> = vec![None; history.len()];
    let mut found: Vec<ReleaseCommits> = Vec::new();
    for (release, id) in releases.iter().enumerate().rev() {
        // All commits below one with an owner have an owner too.
        let mut open: Vec<usize> = positions.get(id).copied().into_iter().collect();
        let date = open.first().map(|&position| history[position].date.clone());
        while let Some(position) = open.pop() {
            if owners[position].is_none() {
                owners[position] = Some(release);
                open.extend(parents(position));
            }
        }
        found.push(ReleaseCommits {
            commits: Vec::new(),
            date: date.unwrap_or_default(),
            previous: None,
        });
    }
    found.reverse();

    for (commit, owner) in history.iter().zip(owners) {
        if let Some(owner) = owner {
            let commits = &mut found[owner].commits;
            commits.push((commit.id.clone(), commit.message.clone()));
        }
    }

    // The newest release in the history of each commit, without the commit itself.
    let at: HashMap<&str, usize> = releases
        .iter()
        .enumerate()
        .map(|(i, id)| (*id, i))
        .collect();
    let mut newest: Vec<Option<usize>> = vec![None; history.len()];
    for position in (0..history.len()).rev() {
        let below = parents(position).filter_map(|parent| {
            let release = at.get(history[parent].id.as_str()).copied();
            release.into_iter().chain(newest[parent]).min()
        });
        newest[position] = below.min();
        if let Some(&release) = at.get(history[position].id.as_str()) {
            found[release].previous = newest[position];
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `graph` has a commit and its parents in each word, as in `c<b,a`.
    fn found(graph: &str, releases: &[&str]) -> Vec<(String, Option<usize>)> {
        let commits: Vec<Commit> = graph
            .split(' ')
            .map(|word| {
                let (id, parents) = word.split_once('<').unwrap_or((word, ""));
                Commit {
                    id: id.to_string(),
                    parents: parents.split(',').map(String::from).collect(),
                    date: "2026-01-01".to_string(),
                    message: String::new(),
                }
            })
            .collect();
        let found = release_commits(&commits, releases).into_iter();
        found
            .map(|release| {
                let ids: Vec<String> = release.commits.into_iter().map(|(id, _)| id).collect();
                (ids.concat(), release.previous)
            })
            .collect()
    }

    fn release(commits: &str, previous: Option<usize>) -> (String, Option<usize>) {
        (commits.to_string(), previous)
    }

    #[test]
    fn each_commit_has_one_release() {
        assert_eq!(
            found("d<c c<b b<a a", &["d", "b"]),
            [release("dc", Some(1)), release("ba", None)]
        );
        // `m` merges the branch with `x`, which has a release.
        let graph = "m<c,x x<a c<a a";
        assert_eq!(
            found(graph, &["m", "c", "x", "a"]),
            [
                release("m", Some(1)),
                release("c", Some(3)),
                release("x", Some(3)),
                release("a", None)
            ]
        );
        // The two releases have the commit `a`, and the last one is the oldest.
        assert_eq!(
            found("c<a x<a a", &["c", "x"]),
            [release("c", None), release("xa", None)]
        );
        // The parent is missing in a shallow clone.
        assert_eq!(found("b<a", &["b"]), [release("b", None)]);
    }
}
