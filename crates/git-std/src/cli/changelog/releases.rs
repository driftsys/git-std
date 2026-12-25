//! Build releases from the commits and tags of the repository.

use anyhow::Result;
use standard_changelog::{ChangelogConfig, VersionRelease};

use crate::git;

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
    prev_tag: Option<&str>,
    config: &ChangelogConfig,
) -> Option<VersionRelease> {
    with_commit_pairs(commits, |refs| {
        standard_changelog::build_release(refs, version, prev_tag, config)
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
    prev_tag: Option<&str>,
    config: &ChangelogConfig,
) -> VersionRelease {
    with_commit_pairs(commits, |refs| {
        standard_changelog::build_tagged_release(refs, version, prev_tag, config)
    })
}

/// Build only the unreleased version (commits since the last tag).
pub(super) fn build_unreleased(
    dir: &std::path::Path,
    config: &ChangelogConfig,
) -> Result<Option<VersionRelease>> {
    let tags = git::collect_tags(dir)?;

    let head_oid = git::head_oid(dir)?;
    let newest_tag_oid = tags.first().map(|(oid, _)| oid.as_str());

    if newest_tag_oid == Some(head_oid.as_str()) {
        return Ok(None);
    }

    let commits = git::walk_commits(dir, &head_oid, newest_tag_oid)?;
    let newest_tag_name = tags.first().map(|(_, name)| name.as_str());

    let mut release =
        match build_release_from_commits(&commits, "Unreleased", newest_tag_name, config) {
            Some(r) => r,
            None => return Ok(None),
        };

    release.date = git::commit_date(dir, &head_oid)?;
    Ok(Some(release))
}

/// Build version releases from git history.
pub(super) fn build_releases(
    dir: &std::path::Path,
    config: &ChangelogConfig,
    tag_prefix: &str,
) -> Result<Vec<VersionRelease>> {
    let tags = git::collect_tags(dir)?;

    let mut releases = Vec::new();

    // Collect commits between HEAD and the newest tag as "Unreleased".
    let head_oid = git::head_oid(dir)?;
    let newest_tag_oid = tags.first().map(|(oid, _)| oid.as_str());
    if newest_tag_oid != Some(head_oid.as_str()) {
        let unreleased_commits = git::walk_commits(dir, &head_oid, newest_tag_oid)?;
        if let Some(release) =
            build_release_from_commits(&unreleased_commits, "Unreleased", None, config)
        {
            let mut release = release;
            release.date = git::commit_date(dir, &head_oid)?;
            releases.push(release);
        }
    }

    let tags = one_tag_per_commit(tags, tag_prefix);

    for (i, (tag_oid, tag_name)) in tags.iter().enumerate() {
        let prev_tag = tags.get(i + 1).map(|(_, name)| name.clone());
        let prev_oid = tags.get(i + 1).map(|(oid, _)| oid.as_str());

        let version = standard_changelog::without_v(tag_name);

        let date = git::commit_date(dir, tag_oid)?;

        let commits = git::walk_commits(dir, tag_oid, prev_oid)?;

        // A release always contains its own commits. An empty range is an
        // extra tag (for example `latest`) and is not a release.
        if commits.is_empty() {
            continue;
        }

        let mut release =
            build_tagged_release_from_commits(&commits, version, prev_tag.as_deref(), config);
        release.date = date;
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

/// Keep one tag per commit, preferring a version-like name over other names
/// such as `latest` or `core@1.2.3`.
///
/// A name is version-like when it starts with a digit after `tag_prefix` is
/// removed, or, when it does not start with `tag_prefix`, after an optional
/// `v` is removed. Of several such names, one with `tag_prefix` is kept, then the
/// highest semantic version, so `v1.0.0` wins over `v1.0.0-rc.1`, or the first one
/// if none is a semantic version.
///
/// The input is ordered newest first; the kept tag takes the position of the
/// first tag seen for its commit.
pub(super) fn one_tag_per_commit(
    tags: Vec<(String, String)>,
    tag_prefix: &str,
) -> Vec<(String, String)> {
    let mut kept: Vec<(String, String)> = Vec::new();
    for (oid, name) in tags {
        match kept.iter_mut().find(|(kept_oid, _)| *kept_oid == oid) {
            Some((_, kept_name)) => {
                let rank = |name: &str| {
                    let version = version_text(name, tag_prefix);
                    (
                        version.is_some(),
                        name.starts_with(tag_prefix),
                        version.and_then(|text| text.parse::<semver::Version>().ok()),
                    )
                };
                if rank(&name) > rank(kept_name) {
                    *kept_name = name;
                }
            }
            None => kept.push((oid, name)),
        }
    }
    kept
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
        assert_eq!(kept(&["latest", "stable"], ""), "latest");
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
