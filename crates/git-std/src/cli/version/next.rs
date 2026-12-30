//! Next version and label for the project or monorepo root.

use super::{VersionOptions, print_error, print_text};
use crate::app::OutputFormat;
use crate::cli::bump::{check_base_files, next_patch, project_version, root_version};
use crate::cli::incomplete_history::HINT;
use crate::config::{ProjectConfig, Scheme};
use crate::git;
use crate::ui;
use std::path::Path;

/// Answer text queries before the first release, or report the missing tag.
pub(super) fn without_tag(
    dir: &Path,
    config: &ProjectConfig,
    opts: &VersionOptions,
    message: &str,
) -> i32 {
    if opts.format == OutputFormat::Json || opts.describe || opts.code || !(opts.next || opts.label)
    {
        return print_error(opts, "GITSTD-VERSION-NO-TAG", message);
    }
    let head = match git::head_oid(dir) {
        Ok(head) => head,
        Err(_) => return print_error(opts, "GITSTD-VERSION-NO-TAG", message),
    };
    match git::shallow::Shallow::read(dir)
        .and_then(|history| history.is_complete(dir, &head, &[], false, None))
    {
        Ok(false) => {
            ui::error(message);
            ui::hint(HINT);
            return 1;
        }
        Ok(_) => {}
        Err(e) => return print_error(opts, "GITSTD-GIT-OPERATION", e.to_string()),
    };

    let root = match git::workdir(dir) {
        Ok(root) => Some(root),
        Err(_) if config.scheme == Scheme::Calver => None,
        Err(e) => return print_error(opts, "GITSTD-GIT-OPERATION", e.to_string()),
    };
    if let Err(stop) = super::stops::check_configuration(root.as_deref(), config) {
        return print_error(opts, stop.code, stop.message);
    }

    let mut current = None;
    let (version, label) = if config.scheme == Scheme::Calver {
        match calver(config, None) {
            Ok(version) => (version, "calver".to_string()),
            Err(e) => return print_error(opts, "GITSTD-INVALID-ARGUMENT", e),
        }
    } else {
        if let Some(workdir) = root.as_deref()
            && let Err(failure) = check_base_files(workdir, config)
        {
            return print_error(opts, "GITSTD-IO-READ", failure.message(workdir));
        }
        current = base_version(dir, config);
        let zero = semver::Version::new(0, 0, 0);
        let base = current.clone().unwrap_or(zero);
        match from_commits(dir, config, &base, &head, None) {
            Ok(plan) => plan,
            Err(e) => return print_error(opts, "GITSTD-GIT-OPERATION", e),
        }
    };
    if label != "none" {
        let current = current.map(|version| version.to_string());
        match super::stops::release(dir, root.as_deref(), config, current.as_deref(), &version) {
            Ok(Some(stop)) => return print_error(opts, stop.code, stop.message),
            Err(e) => return print_error(opts, "GITSTD-GIT-OPERATION", e.to_string()),
            Ok(None) => {}
        }
    }
    print_text(opts, "", None, Some(&version), Some(&label), None)
}

/// Use the same files as the bump before the first release.
fn base_version(dir: &Path, config: &ProjectConfig) -> Option<semver::Version> {
    if config.monorepo {
        root_version(dir, config)
    } else {
        project_version(dir, config)
    }
}

/// The next version and the bump label, as `git std bump` plans them.
///
/// With the patch scheme, these are the next patch version and `patch`: the
/// label does not depend on the kind of the commits. In monorepo mode, the root
/// gets a new version only if there is a commit since its last tag: without a
/// commit, these are the current version and `none`.
pub(super) fn from_commits(
    dir: &Path,
    config: &ProjectConfig,
    cur_ver: &semver::Version,
    head_oid: &str,
    tag_oid: Option<&str>,
) -> Result<(String, String), String> {
    let raw_commits = git::walk_commits(dir, head_oid, tag_oid).map_err(|e| e.to_string())?;

    if config.scheme == Scheme::Patch {
        return Ok(if config.monorepo && raw_commits.is_empty() {
            (cur_ver.to_string(), "none".to_string())
        } else {
            let next = next_patch(cur_ver)?;
            (next.to_string(), "patch".to_string())
        });
    }

    let parsed: Vec<standard_commit::ConventionalCommit> = raw_commits
        .iter()
        .filter_map(|(_, msg)| standard_commit::parse(msg).ok())
        .collect();

    let bump_level = standard_version::determine_bump(&parsed);

    let (next_ver, label) = match bump_level {
        None => (cur_ver.clone(), "none".to_string()),
        Some(level) => {
            let next = standard_version::apply_bump(cur_ver, level);
            let is_pre1 = cur_ver.major == 0;
            let label_str = match (level, is_pre1) {
                (standard_version::BumpLevel::Major, true) => "minor",
                (standard_version::BumpLevel::Minor, true) => "patch",
                (standard_version::BumpLevel::Patch, _) => "patch",
                (standard_version::BumpLevel::Major, false) => "major",
                (standard_version::BumpLevel::Minor, false) => "minor",
            };
            (next, label_str.to_string())
        }
    };

    Ok((next_ver.to_string(), label))
}

/// The first version of the period or the next counter in the same period.
pub(super) fn calver(config: &ProjectConfig, cur_ver: Option<&str>) -> Result<String, String> {
    let date = crate::cli::bump::detect::today_calver_date();
    standard_version::calver::next_version(&config.versioning.calver_format, date, cur_ver)
        .map_err(|e| e.to_string())
}

/// A calver root needs a commit after its tag to get a new version.
pub(super) fn has_calver_release(
    dir: &Path,
    config: &ProjectConfig,
    tag_oid: &str,
) -> Result<bool, git::GitError> {
    if !config.monorepo {
        return Ok(true);
    }
    git::range_has_commits(dir, &format!("{tag_oid}..HEAD"))
}
