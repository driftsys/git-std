//! Build releases from the commits and tags of the repository.

use std::collections::HashSet;

use anyhow::Result;
use standard_changelog::{ChangelogConfig, VersionRelease};

use crate::git;

use super::history::release_commits;

/// Shorten each commit id to 7 characters and call `f` with `(&str, &str)` pairs.
fn with_commit_pairs<T>(commits: &[(String, String)], f: impl FnOnce(&[(&str, &str)]) -> T) -> T {
    let pairs: Vec<(String, &str)> = commits
        .iter()
        .map(|(oid, msg)| (oid[..7].to_string(), msg.as_str()))
        .collect();
    let refs: Vec<(&str, &str)> = pairs.iter().map(|(h, m)| (h.as_str(), *m)).collect();
    f(&refs)
}

/// Convert raw `(String, String)` commits to `(&str, &str)` pairs and call
/// `standard_changelog::build_release`.
pub(crate) fn build_release_from_commits(
    commits: &[(String, String)],
    version: &str,
    compare: Option<(&str, &str)>,
    config: &ChangelogConfig,
) -> Option<VersionRelease> {
    with_commit_pairs(commits, |refs| {
        standard_changelog::build_release(refs, version, compare, config)
    })
}

/// Convert raw `(String, String)` commits to `(&str, &str)` pairs and call
/// `standard_changelog::build_tagged_release`.
///
/// Always returns a release, even when no commit is visible. Use this for
/// tagged versions; use [`build_release_from_commits`] for "Unreleased".
pub(crate) fn build_tagged_release_from_commits(
    commits: &[(String, String)],
    version: &str,
    compare: Option<(&str, &str)>,
    config: &ChangelogConfig,
) -> VersionRelease {
    with_commit_pairs(commits, |refs| {
        standard_changelog::build_tagged_release(refs, version, compare, config)
    })
}

/// The tags of the releases, newest first, with one tag for each commit.
///
/// The order is the one of the commits. The date of a tag does not count, so a tag that
/// is added to a commit later does not move its release.
fn release_tags(dir: &std::path::Path, tag_prefix: &str) -> Result<Vec<(String, String)>> {
    let mut tags = one_tag_per_commit(git::collect_commit_tags(dir)?, tag_prefix);
    let positions = git::tagged_history(dir)?;
    tags.sort_by_key(|(oid, _)| positions.get(oid).copied());
    Ok(tags)
}

/// The changes in `HEAD` that no tag contains, without the commits `excluded`. The
/// compare link starts at `prev_tag`.
fn unreleased(
    dir: &std::path::Path,
    prev_tag: Option<&str>,
    excluded: &HashSet<&str>,
    config: &ChangelogConfig,
) -> Result<Option<VersionRelease>> {
    let mut commits = git::walk_untagged(dir)?;
    commits.retain(|(id, _)| !excluded.contains(id.as_str()));
    let compare = prev_tag.map(|tag| (tag, "HEAD"));
    let Some(mut release) = build_release_from_commits(&commits, "Unreleased", compare, config)
    else {
        return Ok(None);
    };
    release.date = git::commit_date(dir, &git::head_oid(dir)?)?;
    Ok(Some(release))
}

/// Build only the unreleased version, without the commits `excluded`.
pub(super) fn build_unreleased(
    dir: &std::path::Path,
    config: &ChangelogConfig,
    tag_prefix: &str,
    excluded: &HashSet<&str>,
) -> Result<Option<VersionRelease>> {
    let tags = release_tags(dir, tag_prefix)?;
    let history = git::tags_in_history(dir)?;
    let newest = tags.iter().find(|(_, name)| history.contains(name));
    unreleased(dir, newest.map(|(_, name)| name.as_str()), excluded, config)
}

/// Build version releases from git history.
pub(super) fn build_releases(
    dir: &std::path::Path,
    config: &ChangelogConfig,
    tag_prefix: &str,
) -> Result<Vec<VersionRelease>> {
    let tags = release_tags(dir, tag_prefix)?;
    let ids: Vec<&str> = tags.iter().map(|(id, _)| id.as_str()).collect();
    let history = git::history(dir, &ids)?;

    let unreleased = unreleased(dir, None, &HashSet::new(), config)?;
    let mut releases: Vec<VersionRelease> = unreleased.into_iter().collect();
    for ((_, tag), found) in tags.iter().zip(release_commits(&history, &ids)) {
        let compare = found.previous.map(|i| (tags[i].1.as_str(), tag.as_str()));
        let version = standard_changelog::without_v(tag);
        let mut release =
            build_tagged_release_from_commits(&found.commits, version, compare, config);
        release.date = found.date;
        releases.push(release);
    }
    Ok(releases)
}

/// The version in the name of a tag: the text after `tag_prefix`, or, for a name
/// that does not start with a non-empty `tag_prefix`, after an optional `v`. It must
/// start with a digit.
fn version_text<'a>(name: &'a str, tag_prefix: &str) -> Option<&'a str> {
    let rest = match name.strip_prefix(tag_prefix) {
        Some(rest) if !tag_prefix.is_empty() => rest,
        _ => name.strip_prefix('v').unwrap_or(name),
    };
    rest.starts_with(|c: char| c.is_ascii_digit())
        .then_some(rest)
}

/// Keep one tag per commit: the one with the highest [`rank`], then the last one in
/// `tags`, which comes from [`git::collect_commit_tags`]. So a tag with a message is
/// kept before one without, and then the oldest one.
///
/// The kept tag takes the position of the first tag seen for its commit.
pub(super) fn one_tag_per_commit(
    tags: Vec<(String, String)>,
    tag_prefix: &str,
) -> Vec<(String, String)> {
    let mut kept: Vec<(String, String)> = Vec::new();
    for (oid, name) in tags {
        match kept.iter_mut().find(|(kept_oid, _)| *kept_oid == oid) {
            Some((_, kept_name)) => {
                if rank(&name, tag_prefix) >= rank(kept_name, tag_prefix) {
                    *kept_name = name;
                }
            }
            None => kept.push((oid, name)),
        }
    }
    kept
}

/// The rank of a tag among the tags of one commit: a version-like name, such as `v1.0.0`,
/// then the tag of a package, such as `core@1.2.3`, then another name with a digit.
///
/// Of the version-like names, one with `tag_prefix` is first, then the highest version.
/// Build metadata does not count.
fn rank(name: &str, tag_prefix: &str) -> impl PartialOrd + use<> {
    let version = version_text(name, tag_prefix);
    let text = version.and_then(|text| text.split('+').next());
    let (numbers, prerelease) = text
        .map(|text| text.split_once('-').unwrap_or((text, "")))
        .unzip();
    // A calver version can have leading zeros, or more than three numbers.
    let numbers = numbers.and_then(|numbers| {
        let parts = numbers.split('.').map(|part| part.parse::<u64>().ok());
        parts.collect::<Option<Vec<_>>>()
    });
    let starts_with_digit = |text: &str| text.starts_with(|c: char| c.is_ascii_digit());
    (
        version.is_some() && name.starts_with(tag_prefix),
        version.is_some(),
        numbers,
        // A version without this part is higher.
        prerelease.and_then(|text| semver::Prerelease::new(text).ok()),
        name.rsplit_once('@')
            .is_some_and(|(_, version)| starts_with_digit(version)),
        name.contains(|c: char| c.is_ascii_digit()),
    )
}

#[cfg(test)]
mod tests {
    use super::{one_tag_per_commit, version_text};

    fn is_version_like(name: &str, tag_prefix: &str) -> bool {
        version_text(name, tag_prefix).is_some()
    }

    /// The tag that remains for one commit with the tags `names`.
    fn kept(names: &[&str], tag_prefix: &str) -> String {
        let tags = names
            .iter()
            .map(|name| ("abc".to_string(), name.to_string()))
            .collect();
        let kept = one_tag_per_commit(tags, tag_prefix);
        assert_eq!(kept.len(), 1);
        kept[0].1.clone()
    }

    #[test]
    fn the_highest_version_of_a_commit_is_kept() {
        assert_eq!(kept(&["v1.0.1", "v1.0.0"], ""), "v1.0.1");
        assert_eq!(kept(&["v1.0.0", "v1.0.1"], ""), "v1.0.1");
        assert_eq!(kept(&["latest", "v1.0.0-rc.1", "v1.0.0"], ""), "v1.0.0");
        assert_eq!(kept(&["v1", "v1.0.0"], ""), "v1.0.0");
        assert_eq!(kept(&["2026.02.0", "2026.01.0"], ""), "2026.02.0");
        assert_eq!(kept(&["app-1.0.1", "core@1.0.1"], "app-"), "app-1.0.1");
        assert_eq!(kept(&["core@1.0.1", "app-1.0.1"], "app-"), "app-1.0.1");
        // Newest first, and the oldest one is kept.
        assert_eq!(kept(&["latest", "stable"], ""), "stable");
        assert_eq!(kept(&["v1.0.0+build.5", "v1.0.0"], ""), "v1.0.0");
        assert_eq!(kept(&["2026.02", "2026.02.0"], ""), "2026.02.0");
        assert_eq!(kept(&["2026.12.26.1", "2026.12.26"], ""), "2026.12.26.1");
        assert_eq!(kept(&["1.0.0", "2.0.0-rc.1"], ""), "2.0.0-rc.1");
        assert_eq!(kept(&["v1.0.0", "v1.0.0+build.5"], ""), "v1.0.0+build.5");
        for (low, high) in [
            ("2026.02.0-rc.1", "2026.02.0"),
            ("2026.02.0-rc.1", "2026.02.0-rc.2"),
            ("1.2.3.0-rc1", "1.2.3.0"),
            ("2026-12-01", "2026-12-02"),
        ] {
            assert_eq!(kept(&[low, high], ""), high);
            assert_eq!(kept(&[high, low], ""), high);
        }
        // The tag of a package.
        assert_eq!(kept(&["core@1.0.0", "build-77"], ""), "core@1.0.0");
        assert_eq!(kept(&["core@1.0.0", "verified"], "v"), "core@1.0.0");
        // The configured prefix is more important than the version.
        assert_eq!(kept(&["v2.0.0", "app-1.1.0"], "app-"), "app-1.1.0");
        assert_eq!(kept(&["2026.12.1", "v1.1.0"], "v"), "v1.1.0");
    }

    #[test]
    fn empty_prefix_falls_back_to_optional_v() {
        assert!(is_version_like("v1.0.0", ""));
        assert!(is_version_like("1.0.0", ""));
        assert!(!is_version_like("latest", ""));
    }

    #[test]
    fn name_with_prefix_needs_a_digit_after_the_prefix() {
        assert!(is_version_like("app-1.0.1", "app-"));
        assert!(!is_version_like("app-latest", "app-"));
    }

    #[test]
    fn name_without_prefix_falls_back_to_optional_v() {
        assert!(is_version_like("v1.0.1", "app-"));
        assert!(is_version_like("1.0.1", "app-"));
        assert!(!is_version_like("core@1.0.1", "app-"));
        assert!(!is_version_like("app-v1.0.1", "app-"));
    }
}
