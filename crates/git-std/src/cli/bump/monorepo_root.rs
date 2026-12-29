//! The version of the root in monorepo mode.

use std::path::Path;

use crate::config::{ProjectConfig, Scheme};
use crate::git;

use super::BumpOptions;
use super::current_version::{latest_release, root_version};
use super::error::machine_or_human_error;

/// The version bump of the root.
pub(super) struct RootPlan {
    /// The version of the last release tag.
    pub(super) prev_version: Option<String>,
    /// The version before the bump, also if there is no release tag.
    pub(super) current_version: Option<String>,
    pub(super) new_version: String,
    pub(super) tag: String,
    pub(super) raw_commits: Vec<(String, String)>,
}

/// Resolve the root release once for the history check and the plan.
pub(super) fn root_release(
    config: &ProjectConfig,
    opts: &BumpOptions,
    dir: &Path,
) -> Result<Option<(String, String)>, i32> {
    let tag_prefix = &config.versioning.tag_prefix;
    let is_calver = config.scheme == Scheme::Calver;
    let latest = if is_calver {
        git::find_latest_calver_tag(dir, tag_prefix).map_err(|error| git_error(opts, error))?
    } else {
        latest_release(dir, config)
            .map_err(|error| git_error(opts, error))?
            .map(|(oid, version)| (oid, version.to_string()))
    };
    Ok(latest)
}

/// Compute the new root version with the scheme of the configuration.
///
/// Returns `None` if no commit since the last root tag gives a new version, or
/// the exit code of a reported error.
pub(super) fn plan_root(
    config: &ProjectConfig,
    opts: &BumpOptions,
    dir: &Path,
    head_oid: &str,
    latest: Option<(String, String)>,
) -> Result<Option<RootPlan>, i32> {
    let tag_prefix = &config.versioning.tag_prefix;
    let is_calver = config.scheme == Scheme::Calver;
    let (tag_oid, prev_version) = latest.unzip();
    let raw_commits = git::walk_commits(dir, head_oid, tag_oid.as_deref())
        .map_err(|error| git_error(opts, error))?;

    let current_version = if is_calver {
        prev_version.clone()
    } else {
        let from_files = || root_version(dir, config).map(|version| version.to_string());
        prev_version.clone().or_else(from_files)
    };
    let new_version = if is_calver {
        next_calver(config, opts, prev_version.as_deref(), &raw_commits)?
    } else {
        next_semver(config, opts, current_version.as_deref(), &raw_commits)?
    };
    Ok(new_version.map(|new_version| RootPlan {
        tag: format!("{tag_prefix}{new_version}"),
        prev_version,
        current_version,
        new_version,
        raw_commits,
    }))
}

fn git_error(opts: &BumpOptions, error: impl std::fmt::Display) -> i32 {
    machine_or_human_error(opts, "GITSTD-GIT-OPERATION", error.to_string(), 2)
}

/// Any commit gives a new version, as for a package.
fn next_calver(
    config: &ProjectConfig,
    opts: &BumpOptions,
    prev_version: Option<&str>,
    raw_commits: &[(String, String)],
) -> Result<Option<String>, i32> {
    if raw_commits.is_empty() {
        return Ok(None);
    }
    let format = &config.versioning.calver_format;
    let date = super::detect::today_calver_date();
    standard_version::calver::next_version(format, date, prev_version)
        .map(Some)
        .map_err(|error| machine_or_human_error(opts, "GITSTD-BUMP-PLAN", error.to_string(), 2))
}

fn next_semver(
    config: &ProjectConfig,
    opts: &BumpOptions,
    current_version: Option<&str>,
    raw_commits: &[(String, String)],
) -> Result<Option<String>, i32> {
    let parsed: Vec<_> = raw_commits
        .iter()
        .filter_map(|(_, message)| standard_commit::parse(message).ok())
        .collect();
    let level = if config.scheme == Scheme::Patch {
        patch_level(opts, None, raw_commits, &parsed)?
    } else {
        standard_version::determine_bump(&parsed)
    };
    let current = current_version
        .and_then(|version| semver::Version::parse(version).ok())
        .unwrap_or_else(|| semver::Version::new(0, 0, 0));
    Ok(level.map(|level| standard_version::apply_bump(&current, level).to_string()))
}

/// The level with `scheme = "patch"`, for the root or for `package`.
///
/// Any commit gives a new version, as in a repository with one package. A
/// breaking change is an error unless `--force` is given.
pub(super) fn patch_level(
    opts: &BumpOptions,
    package: Option<&str>,
    raw_commits: &[(String, String)],
    parsed: &[standard_commit::ConventionalCommit],
) -> Result<Option<standard_version::BumpLevel>, i32> {
    if !opts.force && parsed.iter().any(|commit| commit.is_breaking) {
        let of_package = package.map(|name| format!(" for '{name}'"));
        let message = format!(
            "breaking change not allowed{} with scheme = \"patch\" (use --force to override)",
            of_package.unwrap_or_default()
        );
        return Err(machine_or_human_error(
            opts,
            "GITSTD-BUMP-POLICY",
            message,
            1,
        ));
    }
    Ok((!raw_commits.is_empty()).then_some(standard_version::BumpLevel::Patch))
}
