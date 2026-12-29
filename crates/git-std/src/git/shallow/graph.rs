//! Check visible history against the parent edges hidden by Git.
use std::collections::{HashMap, HashSet};

pub(super) type Graph = HashMap<String, Vec<String>>;

pub(super) fn graph(lines: &str) -> Graph {
    lines
        .lines()
        .filter_map(|line| {
            let mut ids = line.split_ascii_whitespace().map(String::from);
            Some((ids.next()?, ids.collect()))
        })
        .collect()
}

pub(super) fn whole<'a>(mut ids: impl Iterator<Item = &'a str>, boundaries: &Graph) -> bool {
    !ids.any(|id| boundaries.contains_key(id))
}

pub(super) fn visible_history<'a>(
    walk: &'a Graph,
    excluded: &'a Graph,
    tip: &'a str,
) -> HashSet<&'a str> {
    if walk.is_empty() {
        return HashSet::from([tip]);
    }
    let mut seen: HashSet<_> = walk.keys().map(String::as_str).collect();
    let mut pending: Vec<_> = walk
        .values()
        .flatten()
        .filter(|p| !walk.contains_key(*p))
        .collect();
    while let Some(id) = pending.pop() {
        if seen.insert(id.as_str())
            && let Some(parents) = excluded.get(id)
        {
            pending.extend(parents);
        }
    }
    seen
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Problem {
    DisconnectedRelease,
    FilteredBoundary,
    HiddenParent,
    ExcludedParent,
    MissingDescent,
}

pub(super) fn check(
    walk: &Graph,
    excluded: &Graph,
    boundaries: &Graph,
    history: &HashSet<&str>,
    filtered: bool,
    release: Option<&str>,
) -> Result<(), Problem> {
    if release.is_some_and(|tag| !history.contains(tag))
        && !whole(history.iter().copied(), boundaries)
    {
        return Err(Problem::DisconnectedRelease);
    }
    if filtered && !whole(walk.keys().map(String::as_str), boundaries) {
        return Err(Problem::FilteredBoundary);
    }
    let mut open = Vec::new();
    for (id, parents) in boundaries {
        if walk.contains_key(id)
            && parents
                .iter()
                .any(|p| !excluded.contains_key(p) || !history.contains(p.as_str()))
        {
            return Err(Problem::HiddenParent);
        }
        if excluded.contains_key(id) {
            if parents.iter().any(|p| walk.contains_key(p)) {
                return Err(Problem::ExcludedParent);
            }
            if parents.iter().any(|p| !excluded.contains_key(p)) {
                open.push(id);
            }
        }
    }
    if !walk.is_empty() && !open.is_empty() && !all_descend(walk, excluded, boundaries, open) {
        return Err(Problem::MissingDescent);
    }
    Ok(())
}

fn all_descend(walk: &Graph, excluded: &Graph, boundaries: &Graph, open: Vec<&String>) -> bool {
    let mut children: HashMap<_, Vec<_>> = HashMap::new();
    for (id, visible) in walk.iter().chain(excluded) {
        for parent in boundaries.get(id).unwrap_or(visible) {
            children.entry(parent).or_default().push(id);
        }
    }
    open.into_iter().all(|start| {
        let mut seen = HashSet::new();
        let mut pending = vec![start];
        while let Some(id) = pending.pop() {
            if seen.insert(id)
                && let Some(next) = children.get(id)
            {
                pending.extend(next);
            }
        }
        walk.keys().all(|id| seen.contains(id))
    })
}
