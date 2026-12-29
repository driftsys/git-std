use super::PackageBumpPlan;
use crate::cli::bump::BumpOptions;
use crate::cli::bump::current_version::package_version;
use crate::cli::bump::error::{git_failure, machine_or_human_error};
use crate::cli::bump::monorepo_root::patch_level;
use crate::cli::bump::package_tags::{
    PackageTags, build_tag_name, find_latest_calver_package_tag, find_latest_package_tag,
    resolve_scheme,
};
use crate::cli::bump::plan::parse_release_level;
use crate::config::{PackageConfig, ProjectConfig, Scheme};
use crate::git;
use std::path::Path;

/// The version after `current`. The first version of a package without a version
/// is 0.1.0.
pub(super) fn next_semver(
    current: Option<&semver::Version>,
    level: standard_version::BumpLevel,
) -> semver::Version {
    current.map_or(semver::Version::new(0, 1, 0), |version| {
        standard_version::apply_bump(version, level)
    })
}

/// Plan a single package bump. Returns `None` if nothing gives a new version, or
/// the exit code of a reported error.
pub(super) fn plan_package(
    dir: &Path,
    pkg: &PackageConfig,
    head_oid: &str,
    tag_template: &str,
    tags: &PackageTags,
    config: &ProjectConfig,
    opts: &BumpOptions,
) -> Result<Option<PackageBumpPlan>, i32> {
    let scheme = resolve_scheme(pkg, &config.scheme);
    if scheme == Scheme::Calver {
        return plan_package_calver(dir, pkg, head_oid, tag_template, tags, config, opts);
    }

    let latest_tag = find_latest_package_tag(tags, tag_template, &pkg.name);

    let tag_oid = latest_tag.as_ref().map(|(oid, _)| oid.as_str());
    let raw_commits = git::walk_commits_for_path(dir, head_oid, tag_oid, &[&pkg.path])
        .map_err(|e| git_failure(opts, format!("{}: cannot walk commits: {e}", pkg.name)))?;

    let forced_level = opts.release_as.as_deref().and_then(parse_release_level);
    if raw_commits.is_empty() && forced_level.is_none() {
        return Ok(None);
    }

    let parsed: Vec<standard_commit::ConventionalCommit> = raw_commits
        .iter()
        .filter_map(|(_, msg)| standard_commit::parse(msg).ok())
        .collect();

    let commit_level = if scheme == Scheme::Patch && latest_tag.is_none() {
        // A change cannot break a package that has no release.
        Some(standard_version::BumpLevel::Patch)
    } else if scheme == Scheme::Patch {
        patch_level(opts, Some(&pkg.name), &raw_commits, &parsed)?
    } else {
        standard_version::determine_bump(&parsed)
    };
    // The level from --release-as does not need a bump-worthy commit.
    let Some(bump_level) = forced_level.or(commit_level) else {
        return Ok(None);
    };

    let cur_ver = latest_tag
        .as_ref()
        .map(|(_, v)| v.clone())
        .or_else(|| package_version(dir, pkg, config));
    let new_version = next_semver(cur_ver.as_ref(), bump_level);

    let prev_version = latest_tag.as_ref().map(|(_, v)| v.to_string());
    let current_version = cur_ver.map(|version| version.to_string());
    let tag_name = build_tag_name(tag_template, &pkg.name, &new_version.to_string());

    Ok(Some(PackageBumpPlan {
        name: pkg.name.clone(),
        path: pkg.path.clone(),
        prev_version,
        current_version,
        new_version: new_version.to_string(),
        bump_level,
        raw_commits,
        tag_name,
        cascade_from: None,
        scheme,
    }))
}

/// Plan a single package bump using calver versioning.
///
/// Any conventional commit touching the package triggers a bump. The date
/// determines the version; if the date period is the same as the previous
/// version, the patch (build) counter increments.
fn plan_package_calver(
    dir: &Path,
    pkg: &PackageConfig,
    head_oid: &str,
    tag_template: &str,
    tags: &PackageTags,
    config: &ProjectConfig,
    opts: &BumpOptions,
) -> Result<Option<PackageBumpPlan>, i32> {
    let latest_tag = find_latest_calver_package_tag(tags, tag_template, &pkg.name);

    let tag_oid = latest_tag.as_ref().map(|(oid, _)| oid.as_str());
    let raw_commits = git::walk_commits_for_path(dir, head_oid, tag_oid, &[&pkg.path])
        .map_err(|e| git_failure(opts, format!("{}: cannot walk commits: {e}", pkg.name)))?;

    if raw_commits.is_empty() {
        return Ok(None);
    }

    let calver_format = &config.versioning.calver_format;
    let date = crate::cli::bump::detect::today_calver_date();
    let prev_ver = latest_tag.as_ref().map(|(_, v)| v.as_str());

    let new_version = standard_version::calver::next_version(calver_format, date, prev_ver)
        .map_err(|e| calver_failure(opts, pkg, &e))?;

    let prev_version = latest_tag.map(|(_, v)| v);
    let tag_name = build_tag_name(tag_template, &pkg.name, &new_version);

    Ok(Some(PackageBumpPlan {
        name: pkg.name.clone(),
        path: pkg.path.clone(),
        current_version: prev_version.clone(),
        prev_version,
        new_version,
        bump_level: standard_version::BumpLevel::Patch,
        raw_commits,
        tag_name,
        cascade_from: None,
        scheme: Scheme::Calver,
    }))
}

pub(super) fn calver_failure(
    opts: &BumpOptions,
    pkg: &PackageConfig,
    error: &standard_version::calver::CalverError,
) -> i32 {
    let message = format!("{}: calver error: {error}", pkg.name);
    machine_or_human_error(opts, "GITSTD-BUMP-PLAN", message, 2)
}
