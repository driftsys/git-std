//! Tag-related git queries implemented via `git` CLI subprocess calls.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use super::cmd::{GitError, git, git_success};
use super::query::head_oid;

/// Whether Git accepts the name of a tag.
pub fn is_valid_tag_name(dir: &Path, name: &str) -> Result<bool, GitError> {
    if name.starts_with('-') {
        return Ok(false);
    }
    git_success(dir, &["check-ref-format", &format!("refs/tags/{name}")])
}

/// Collect all tags as `(commit_sha, tag_name)` pairs sorted by creator date (newest first, ties broken by
/// descending version name).
///
/// For annotated tags the dereferenced commit OID is used.
pub fn collect_tags(dir: &Path) -> Result<Vec<(String, String)>, GitError> {
    let tags = read_tags(dir, false)?;
    Ok(tags.into_iter().map(|tag| (tag.commit, tag.name)).collect())
}

/// Like [`collect_tags`], without the tags of a tree or a blob, which have no history.
///
/// The tags without a message are first, because they have the date of their commit.
pub fn collect_commit_tags(dir: &Path) -> Result<Vec<(String, String)>, GitError> {
    let mut tags = read_tags(dir, true)?;
    tags.sort_by_key(|tag| tag.is_annotated);
    Ok(tags.into_iter().map(|tag| (tag.commit, tag.name)).collect())
}

struct Tag {
    commit: String,
    name: String,
    is_annotated: bool,
}

fn read_tags(dir: &Path, has_only_commits: bool) -> Result<Vec<Tag>, GitError> {
    let output = git(
        dir,
        &[
            "for-each-ref",
            // The last --sort key is the primary key. The version sort breaks
            // ties between tags created within the same second.
            "--sort=-version:refname",
            "--sort=-creatordate",
            "--format=%(objecttype) %(*objecttype) %(objectname) %(*objectname) %(refname:strip=2)",
            "refs/tags/",
        ],
    )?;

    let mut tags = Vec::new();
    for line in output.lines() {
        let parts: Vec<&str> = line.splitn(5, ' ').collect();
        let [object_type, target_type, object, target, name] = parts[..] else {
            continue;
        };
        let kinds = [object_type, target_type];
        if has_only_commits && kinds.iter().any(|kind| ["tree", "blob"].contains(kind)) {
            continue;
        }
        // Use dereferenced OID for annotated tags, otherwise the tag OID itself.
        let mut oid = if target.is_empty() { object } else { target }.to_string();
        // Before Git 2.44, the target of a tag of a tag is the inner tag.
        if target_type == "tag" {
            let commit = format!("refs/tags/{name}^{{commit}}");
            match git(dir, &["rev-parse", "--verify", "--quiet", &commit]) {
                Ok(commit) => oid = commit.trim().to_string(),
                Err(_) if has_only_commits => continue,
                Err(_) => {}
            }
        }
        tags.push(Tag {
            commit: oid,
            name: name.to_string(),
            is_annotated: object_type == "tag",
        });
    }
    Ok(tags)
}

/// The position of each commit in the history of all tags. A commit comes before its
/// parents, and otherwise the newest one is first.
pub fn tagged_history(dir: &Path) -> Result<HashMap<String, usize>, GitError> {
    let commits = git(dir, &["rev-list", "--date-order", "--tags"])?;
    let positions = commits.lines().enumerate();
    Ok(positions
        .map(|(index, id)| (id.to_string(), index))
        .collect())
}

/// The names of the tags in the history of `HEAD`. None if there is no commit.
pub fn tags_in_history(dir: &Path) -> Result<HashSet<String>, GitError> {
    if head_oid(dir).is_err() {
        return Ok(HashSet::new());
    }
    let format = "--format=%(refname:strip=2)";
    let args = ["for-each-ref", "--merged=HEAD", format, "refs/tags/"];
    Ok(git(dir, &args)?.lines().map(String::from).collect())
}

/// Remove the semver tags with `prefix` that are not releases of this branch.
///
/// A tag outside `history` counts only if `version_in_files` is not lower than
/// its version: a squash merge can bring a release to the branch without its tag.
/// If no tag counts and the
/// files have no version or 0.0.0, all tags stay.
pub fn retain_releases(
    tags: &mut Vec<(String, String)>,
    history: &HashSet<String>,
    prefix: &str,
    version_in_files: impl FnOnce() -> Option<semver::Version>,
) {
    let version = |name: &str| semver::Version::parse(name.strip_prefix(prefix)?).ok();
    let is_outside = |name: &String| version(name).is_some() && !history.contains(name);
    if !tags.iter().any(|(_, name)| is_outside(name)) {
        return;
    }
    let is_placeholder = |v: &semver::Version| (v.major, v.minor, v.patch) == (0, 0, 0);
    let in_files = version_in_files().filter(|version| !is_placeholder(version));
    let counts = |name: &String| {
        !is_outside(name)
            || version(name)
                .zip(in_files.as_ref())
                // Without build metadata, which the version in the files lost.
                .is_some_and(|(tag, file)| tag.cmp_precedence(file).is_le())
    };
    let has_release = tags
        .iter()
        .any(|(_, name)| version(name).is_some() && counts(name));
    if has_release || in_files.is_some() {
        tags.retain(|(_, name)| counts(name));
    }
}

/// The commit and the version of the highest semver tag with `prefix`.
pub fn highest_version_tag(
    tags: &[(String, String)],
    prefix: &str,
) -> Option<(String, semver::Version)> {
    let mut best: Option<(String, semver::Version)> = None;
    for (oid, name) in tags {
        let ver_str = match name.strip_prefix(prefix) {
            Some(s) => s,
            None => continue,
        };
        let ver = match semver::Version::parse(ver_str) {
            Ok(v) => v,
            Err(_) => continue,
        };
        match &best {
            Some((_, current_best)) if ver <= *current_best => {}
            _ => {
                best = Some((oid.clone(), ver));
            }
        }
    }
    best
}

/// Find the latest calver tag matching the given prefix.
///
/// Returns `(commit_sha, version_string)`. Tags are already sorted by
/// creator date (newest first) via [`collect_tags`], so the first match wins.
pub fn find_latest_calver_tag(
    dir: &Path,
    prefix: &str,
) -> Result<Option<(String, String)>, GitError> {
    let tags = collect_tags(dir)?;
    for (oid, name) in tags {
        let ver_str = match name.strip_prefix(prefix) {
            Some(s) => s,
            None => continue,
        };
        // Calver tags start with a digit (e.g. 2024.3.0).
        if ver_str.starts_with(|c: char| c.is_ascii_digit()) {
            return Ok(Some((oid, ver_str.to_string())));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicI64, Ordering};

    static COMMIT_TIME: AtomicI64 = AtomicI64::new(1_800_000_000);

    fn next_timestamp() -> String {
        let ts = COMMIT_TIME.fetch_add(1, Ordering::SeqCst);
        format!("{ts} +0000")
    }

    fn init_repo(dir: &Path) {
        std::process::Command::new("git")
            .current_dir(dir)
            .args(["init"])
            .output()
            .unwrap();
        std::process::Command::new("git")
            .current_dir(dir)
            .args(["config", "user.name", "Test"])
            .output()
            .unwrap();
        std::process::Command::new("git")
            .current_dir(dir)
            .args(["config", "user.email", "test@test.com"])
            .output()
            .unwrap();
    }

    fn commit(dir: &Path, message: &str) -> String {
        let ts = next_timestamp();
        let filename = format!("file-{}.txt", &ts[..10]);
        std::fs::write(dir.join(&filename), message).unwrap();
        std::process::Command::new("git")
            .current_dir(dir)
            .args(["add", &filename])
            .output()
            .unwrap();
        let output = std::process::Command::new("git")
            .current_dir(dir)
            .args(["commit", "-m", message])
            .env("GIT_COMMITTER_DATE", &ts)
            .env("GIT_AUTHOR_DATE", &ts)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "git commit failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        git(dir, &["rev-parse", "HEAD"]).unwrap()
    }

    fn tag(dir: &Path, name: &str) {
        let ts = next_timestamp();
        let output = std::process::Command::new("git")
            .current_dir(dir)
            .args(["tag", "-a", name, "-m", name])
            .env("GIT_COMMITTER_DATE", &ts)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "git tag failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[test]
    fn valid_tag_names() {
        let dir = tempfile::tempdir().unwrap();
        init_repo(dir.path());
        for name in ["My Web@1.0.0", "a~1.0.0", "a..b", "-a@1.0.0"] {
            assert!(!is_valid_tag_name(dir.path(), name).unwrap(), "{name}");
        }
        assert!(is_valid_tag_name(dir.path(), "@s/web@1.0.0").unwrap());
    }

    #[test]
    fn find_latest_version_tag_empty_repo() {
        let dir = tempfile::tempdir().unwrap();
        init_repo(dir.path());
        commit(dir.path(), "chore: init");

        let result = highest_version_tag(&collect_tags(dir.path()).unwrap(), "v");
        assert!(result.is_none());
    }

    #[test]
    fn find_latest_version_tag_with_tags() {
        let dir = tempfile::tempdir().unwrap();
        init_repo(dir.path());
        commit(dir.path(), "chore: init");
        tag(dir.path(), "v1.0.0");
        commit(dir.path(), "feat: feature");
        tag(dir.path(), "v1.1.0");
        commit(dir.path(), "feat: another");
        tag(dir.path(), "v2.0.0");

        let (_, ver) = highest_version_tag(&collect_tags(dir.path()).unwrap(), "v").unwrap();
        assert_eq!(ver, semver::Version::new(2, 0, 0));
    }

    #[test]
    fn collect_tags_sorted_by_date() {
        let dir = tempfile::tempdir().unwrap();
        init_repo(dir.path());
        commit(dir.path(), "chore: init");
        tag(dir.path(), "v0.1.0");
        commit(dir.path(), "feat: feature");
        tag(dir.path(), "v0.2.0");

        let tags = collect_tags(dir.path()).unwrap();
        assert_eq!(tags.len(), 2);
        assert_eq!(tags[0].1, "v0.2.0");
        assert_eq!(tags[1].1, "v0.1.0");
    }
}
