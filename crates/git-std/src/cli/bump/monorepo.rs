//! Per-package version planning for monorepo workspaces.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::Serialize;
use yansi::Paint;

use crate::app::OutputFormat;
use crate::config::deps::{self, DependencyGraph};
use crate::config::{PackageConfig, ProjectConfig, Scheme};
use crate::contract::ContractMetadata;
use crate::ecosystem::{CrateVersions, LockSyncs, PackageVersions, VersionFileFailure};
use crate::git;
use crate::ui;

use super::BumpOptions;
use super::current_version::{check_release_paths, package_version, released_files};
use super::error::{
    git_failure, lifecycle_failure, machine_or_human_error, read_changelog, refuse_existing_tag,
    version_file_failure,
};
use super::lifecycle::run_lifecycle_hook;
use super::monorepo_options::refused_level;
use super::monorepo_root::{RootPlan, patch_level, plan_root};
use super::package_tags::{
    PackageTags, build_tag_name, find_latest_calver_package_tag, find_latest_package_tag,
    package_release_tags, resolve_scheme,
};
use super::plan::parse_release_level;
use super::push::{
    print_planned_push, push_release, push_target, refuse_submodule_only_push, release_push_command,
};
use super::renamed_packages::refuse_renamed_packages;
use super::result::print_skipped;
use super::shared_tags::{refuse_equal_tags, refuse_shared_tags};
use super::version_files::DEPENDENCIES;

/// A per-package bump plan entry.
pub(crate) struct PackageBumpPlan {
    /// Package name.
    pub name: String,
    /// Path to the package root, relative to the repository root.
    pub path: String,
    /// Previous version string, if a tag was found.
    pub prev_version: Option<String>,
    /// The version before the bump, also if there is no release tag.
    pub current_version: Option<String>,
    /// Computed next version string.
    pub new_version: String,
    /// Determined bump level.
    pub bump_level: standard_version::BumpLevel,
    /// Raw commits `(sha, message)` that touched this package.
    pub raw_commits: Vec<(String, String)>,
    /// Full tag name for the new version.
    pub tag_name: String,
    /// If this bump was caused (or elevated) by a dependency cascade, the
    /// source package name is recorded here.
    pub cascade_from: Option<String>,
    /// The scheme that gave the new version.
    pub scheme: Scheme,
}

/// JSON schema for a per-package bump plan entry.
#[derive(Serialize)]
struct PackagePlanJson {
    name: String,
    path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    previous_version: Option<String>,
    new_version: String,
    bump_level: String,
    tag: String,
    commit_count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    cascade_from: Option<String>,
}

/// JSON schema for the full monorepo bump plan.
#[derive(Serialize)]
struct MonorepoPlanJson {
    #[serde(flatten)]
    metadata: ContractMetadata,
    status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    root_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    root_previous_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    root_tag: Option<String>,
    packages: Vec<PackagePlanJson>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pushed_to: Option<String>,
    dry_run: bool,
}

/// Format a bump level as a human-readable reason string.
///
/// When `is_pre1` is true, labels reflect the pre-1.0 downshift
/// (Major→minor, Minor→patch).
fn bump_reason(level: standard_version::BumpLevel, is_pre1: bool) -> &'static str {
    match (level, is_pre1) {
        (standard_version::BumpLevel::Major, true) => "minor \u{2014} breaking change (pre-1.0)",
        (standard_version::BumpLevel::Minor, true) => "patch \u{2014} new feature (pre-1.0)",
        (standard_version::BumpLevel::Patch, true) => "patch \u{2014} bug fix",
        (standard_version::BumpLevel::Major, false) => "major \u{2014} breaking change",
        (standard_version::BumpLevel::Minor, false) => "minor \u{2014} new feature",
        (standard_version::BumpLevel::Patch, false) => "patch \u{2014} bug fix",
    }
}

/// The version after `current`. The first version of a package without a version
/// is 0.1.0.
fn next_semver(
    current: Option<&semver::Version>,
    level: standard_version::BumpLevel,
) -> semver::Version {
    current.map_or(semver::Version::new(0, 1, 0), |version| {
        standard_version::apply_bump(version, level)
    })
}

/// Plan a single package bump. Returns `None` if nothing gives a new version, or
/// the exit code of a reported error.
fn plan_package(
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
    let date = super::detect::today_calver_date();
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

fn calver_failure(
    opts: &BumpOptions,
    pkg: &PackageConfig,
    error: &standard_version::calver::CalverError,
) -> i32 {
    let message = format!("{}: calver error: {error}", pkg.name);
    machine_or_human_error(opts, "GITSTD-BUMP-PLAN", message, 2)
}

const NOTHING_TO_BUMP: &str = "no bump-worthy commits found in any package";

/// Plan version bumps for all packages in a monorepo.
///
/// In dry-run mode, prints the plan. Otherwise, applies the bump:
/// updates version files, generates changelogs, creates a commit, and tags.
pub(super) fn plan_monorepo_bump(
    config: &ProjectConfig,
    opts: &BumpOptions,
    packages_filter: &[String],
) -> i32 {
    let dir = Path::new(".");

    let workdir = match git::workdir(dir) {
        Ok(w) => w,
        Err(_) => {
            return git_failure(opts, "bare repository not supported");
        }
    };

    let all_packages = config.resolved_packages(&workdir);
    if all_packages.is_empty() {
        return machine_or_human_error(
            opts,
            "GITSTD-BUMP-PLAN",
            "monorepo = true but no packages found (configure [[packages]] or use a supported workspace layout)",
            2,
        );
    }

    let head_oid = match git::head_oid(dir) {
        Ok(oid) => oid,
        Err(e) => {
            return git_failure(opts, format!("cannot resolve HEAD: {e}"));
        }
    };

    let tag_template = &config.versioning.tag_template;

    // Collect all tags once to avoid O(n) git subprocess calls.
    let all_tags = match package_release_tags(&workdir, config, &all_packages) {
        Ok(tags) => tags,
        Err(e) => {
            return git_failure(opts, format!("cannot read tags: {e}"));
        }
    };

    if let Err(code) = refuse_renamed_packages(opts, &workdir, config, &all_packages) {
        return code;
    }

    let packages: Vec<&PackageConfig> = if packages_filter.is_empty() {
        all_packages.iter().collect()
    } else {
        let filtered: Vec<&PackageConfig> = all_packages
            .iter()
            .filter(|p| packages_filter.iter().any(|f| f == &p.name))
            .collect();
        if filtered.is_empty() {
            return machine_or_human_error(
                opts,
                "GITSTD-INVALID-ARGUMENT",
                "no packages matched the --package filter",
                2,
            );
        }
        filtered
    };

    if let Some(reason) = refused_level(config, opts, &packages) {
        return machine_or_human_error(opts, "GITSTD-INVALID-ARGUMENT", reason, 2);
    }

    let root_release = match super::history::check_monorepo(
        &workdir, opts, config, &head_oid, &all_tags, &packages,
    ) {
        Ok(release) => release,
        Err(code) => return code,
    };

    // A level applies only to a package that has a release.
    let untagged = packages
        .iter()
        .find(|pkg| find_latest_package_tag(&all_tags, tag_template, &pkg.name).is_none());
    if let (Some(_), Some(pkg)) = (&opts.release_as, untagged) {
        return machine_or_human_error(
            opts,
            "GITSTD-INVALID-ARGUMENT",
            format!(
                "--release-as cannot be used for the first release of a package: \
                 '{}' has no release tag on this branch",
                pkg.name
            ),
            2,
        );
    }

    // Plan per-package bumps.
    let mut package_plans: Vec<PackageBumpPlan> = Vec::new();
    for pkg in &packages {
        match plan_package(
            &workdir,
            pkg,
            &head_oid,
            tag_template,
            &all_tags,
            config,
            opts,
        ) {
            Ok(plan) => package_plans.extend(plan),
            Err(code) => return code,
        }
    }

    // Apply dependency cascade when not filtering to specific packages.
    if packages_filter.is_empty() {
        let dep_graph = deps::resolve_dependency_graph(&workdir, &all_packages);
        if !dep_graph.is_empty()
            && let Err(code) = apply_cascade(
                &workdir,
                &mut package_plans,
                &all_packages,
                &dep_graph,
                &all_tags,
                config,
                opts,
            )
        {
            return code;
        }
    }

    let root_plan = match plan_root(config, opts, dir, &head_oid, root_release) {
        Ok(plan) => plan,
        Err(code) => return code,
    };

    if package_plans.is_empty() && root_plan.is_none() {
        ui::blank();
        ui::info(NOTHING_TO_BUMP);
        ui::blank();
        if opts.format == OutputFormat::Json {
            print_skipped(NOTHING_TO_BUMP);
        }
        return 0;
    }

    if let Err(code) = refuse_submodule_only_push(dir, opts) {
        return code;
    }
    let released: Vec<&str> = package_plans
        .iter()
        .map(|plan| plan.name.as_str())
        .collect();
    if let Err(failure) = check_release_paths(&workdir, config, &released, root_plan.is_some()) {
        return version_file_failure(opts, &workdir, &failure);
    }

    if let Err(code) = refuse_equal_tags(opts, root_plan.as_ref(), &package_plans) {
        return code;
    }
    let root_tag = root_plan.iter().map(|plan| plan.tag.as_str());
    let package_tags = package_plans.iter().map(|plan| plan.tag_name.as_str());
    if let Err(code) = refuse_existing_tag(dir, opts, root_tag.chain(package_tags)) {
        return code;
    }

    // Find a changelog that cannot be read before the bump changes anything.
    if !opts.skip_changelog {
        let packages = package_plans.iter().map(|plan| workdir.join(&plan.path));
        let root = root_plan.iter().map(|_| workdir.clone());
        for changelog_dir in packages.chain(root) {
            let path = changelog_dir.join("CHANGELOG.md");
            if let Err(code) = read_changelog(opts, &workdir, &path) {
                return code;
            }
        }
    }

    if opts.dry_run {
        if opts.format == OutputFormat::Json {
            print_plan_json(&root_plan, &package_plans, opts);
        } else {
            print_plan_text(
                &root_plan,
                &package_plans,
                &config.versioning.tag_prefix,
                opts,
            );
        }
        return 0;
    }

    finalize_monorepo_bump(dir, &workdir, config, opts, &root_plan, &package_plans)
}

/// Apply dependency cascade: when a package bumps, its dependents get at
/// least a patch bump. Iterates until stable (transitive cascade).
/// Returns the exit code of a reported error.
fn apply_cascade(
    workdir: &Path,
    plans: &mut Vec<PackageBumpPlan>,
    all_packages: &[PackageConfig],
    dep_graph: &DependencyGraph,
    tags: &PackageTags,
    config: &ProjectConfig,
    opts: &BumpOptions,
) -> Result<(), i32> {
    let tag_template = &config.versioning.tag_template;
    let pkg_by_name: std::collections::HashMap<&str, &PackageConfig> =
        all_packages.iter().map(|p| (p.name.as_str(), p)).collect();

    // Iterate until no new cascade bumps are added.
    loop {
        let bumped: HashSet<String> = plans.iter().map(|p| p.name.clone()).collect();
        let mut new_cascades: Vec<PackageBumpPlan> = Vec::new();

        for plan in plans.iter() {
            for dependent_name in dep_graph.dependents_of(&plan.name) {
                if bumped.contains(dependent_name.as_str()) {
                    continue;
                }
                let Some(pkg) = pkg_by_name.get(dependent_name.as_str()) else {
                    continue;
                };

                let cascade_plan = create_cascade_plan(
                    workdir,
                    pkg,
                    tag_template,
                    &plan.name,
                    tags,
                    config,
                    opts,
                )?;
                new_cascades.push(cascade_plan);
            }
        }

        if new_cascades.is_empty() {
            break;
        }

        // Deduplicate (a package may be reachable from multiple bumped deps).
        let mut seen = HashSet::new();
        new_cascades.retain(|p| seen.insert(p.name.clone()));

        plans.extend(new_cascades);
    }
    Ok(())
}

/// Create a cascade patch bump for a dependent package.
fn create_cascade_plan(
    workdir: &Path,
    pkg: &PackageConfig,
    tag_template: &str,
    cascade_source: &str,
    tags: &PackageTags,
    config: &ProjectConfig,
    opts: &BumpOptions,
) -> Result<PackageBumpPlan, i32> {
    let scheme = resolve_scheme(pkg, &config.scheme);

    if scheme == Scheme::Calver {
        return create_cascade_plan_calver(pkg, tag_template, cascade_source, tags, config, opts);
    }

    let latest_tag = find_latest_package_tag(tags, tag_template, &pkg.name);

    let cur_ver = latest_tag
        .as_ref()
        .map(|(_, v)| v.clone())
        .or_else(|| package_version(workdir, pkg, config));
    let new_version = next_semver(cur_ver.as_ref(), standard_version::BumpLevel::Patch);

    let prev_version = latest_tag.as_ref().map(|(_, v)| v.to_string());
    let current_version = cur_ver.map(|version| version.to_string());
    let tag_name = build_tag_name(tag_template, &pkg.name, &new_version.to_string());

    Ok(PackageBumpPlan {
        name: pkg.name.clone(),
        path: pkg.path.clone(),
        prev_version,
        current_version,
        new_version: new_version.to_string(),
        bump_level: standard_version::BumpLevel::Patch,
        raw_commits: Vec::new(),
        tag_name,
        cascade_from: Some(cascade_source.to_string()),
        scheme,
    })
}

/// Create a cascade calver bump for a dependent package.
fn create_cascade_plan_calver(
    pkg: &PackageConfig,
    tag_template: &str,
    cascade_source: &str,
    tags: &PackageTags,
    config: &ProjectConfig,
    opts: &BumpOptions,
) -> Result<PackageBumpPlan, i32> {
    let latest_tag = find_latest_calver_package_tag(tags, tag_template, &pkg.name);

    let calver_format = &config.versioning.calver_format;
    let date = super::detect::today_calver_date();
    let prev_ver = latest_tag.as_ref().map(|(_, v)| v.as_str());

    let new_version = standard_version::calver::next_version(calver_format, date, prev_ver)
        .map_err(|e| calver_failure(opts, pkg, &e))?;

    let prev_version = latest_tag.map(|(_, v)| v);
    let tag_name = build_tag_name(tag_template, &pkg.name, &new_version);

    Ok(PackageBumpPlan {
        name: pkg.name.clone(),
        path: pkg.path.clone(),
        current_version: prev_version.clone(),
        prev_version,
        new_version,
        bump_level: standard_version::BumpLevel::Patch,
        raw_commits: Vec::new(),
        tag_name,
        cascade_from: Some(cascade_source.to_string()),
        scheme: Scheme::Calver,
    })
}

// ── Finalize (actual apply) ─────────────────────────────────────────

/// JSON output schema for the monorepo bump result.
#[derive(Serialize)]
struct MonorepoBumpResultJson {
    #[serde(flatten)]
    metadata: ContractMetadata,
    status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    root_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    root_previous_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    root_tag: Option<String>,
    packages: Vec<PackagePlanJson>,
    synced_locks: Vec<String>,
    changelog: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    commit: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pushed_to: Option<String>,
    dry_run: bool,
}

/// Execute the monorepo bump: write version files, generate changelogs,
/// create a single commit, and apply multiple tags.
///
/// Each lifecycle hook runs once for the whole bump, at the same point as in a
/// single-package bump.
fn finalize_monorepo_bump(
    dir: &Path,
    workdir: &Path,
    config: &ProjectConfig,
    opts: &BumpOptions,
    root_plan: &Option<RootPlan>,
    package_plans: &[PackageBumpPlan],
) -> i32 {
    let changelog_config = config.to_changelog_config();
    let host = git::detect_host(dir);

    let released: Vec<&str> = package_plans
        .iter()
        .map(|plan| plan.name.as_str())
        .collect();
    let files_before = released_files(workdir, config, &released, root_plan.is_some());
    if let Err(code) = run_lifecycle_hook("pre-bump", &[], opts.format) {
        return lifecycle_failure(opts, "pre-bump", code);
    }
    // The hook can change a version file.
    let checked = check_release_paths(workdir, config, &released, root_plan.is_some())
        .and_then(|()| crate::ecosystem::check_versions_kept(&files_before));
    if let Err(failure) = checked {
        return version_file_failure(opts, workdir, &failure);
    }
    if let Err(code) = refuse_shared_tags(opts, workdir, config) {
        return code;
    }

    let (all_modified, all_synced_locks) =
        match write_versions(workdir, config, opts, root_plan, package_plans) {
            Ok(written) => written,
            Err(failure) => return version_file_failure(opts, workdir, &failure),
        };

    // The packages can get a new version when the root does not.
    let root_version: Vec<&str> = root_plan.iter().map(|r| r.new_version.as_str()).collect();
    if let Err(code) = run_lifecycle_hook("post-version", &root_version, opts.format) {
        return lifecycle_failure(opts, "post-version", code);
    }

    let mut all_modified = all_modified;
    if !opts.skip_changelog {
        let result = write_changelogs(
            workdir,
            config,
            &changelog_config,
            &host,
            root_plan,
            package_plans,
            opts,
        );
        match result {
            Ok(changelog_paths) => all_modified.extend(changelog_paths),
            Err(code) => return code,
        }
        if let Err(code) = run_lifecycle_hook("post-changelog", &[], opts.format) {
            return lifecycle_failure(opts, "post-changelog", code);
        }
    }

    if let Err(code) = commit_and_tag(
        dir,
        workdir,
        opts,
        root_plan,
        package_plans,
        &all_modified,
        &all_synced_locks,
    ) {
        return code;
    }

    let tags = release_tags(root_plan, package_plans);
    if let Err(code) = push_release(dir, opts, &tags) {
        return code;
    }
    // The hook can check out another branch.
    let push_command = release_push_command(dir, opts, &tags);

    if !opts.no_commit
        && let Err(code) = run_lifecycle_hook("post-bump", &[], opts.format)
    {
        return lifecycle_failure(opts, "post-bump", code);
    }

    emit_result(
        opts,
        root_plan,
        package_plans,
        all_synced_locks,
        push_command,
    );
    0
}

/// Update version files for all packages and the root, and sync lock files.
/// Returns the modified paths and the synced lock files to release.
fn write_versions(
    workdir: &Path,
    config: &ProjectConfig,
    opts: &BumpOptions,
    root_plan: &Option<RootPlan>,
    package_plans: &[PackageBumpPlan],
) -> Result<(Vec<PathBuf>, Vec<String>), VersionFileFailure> {
    let mut updated = Vec::new();
    let result = write_version_files(workdir, config, root_plan, package_plans, &mut updated);
    // After a failure too, the packages before the one that failed have the new version.
    if opts.format != OutputFormat::Json {
        print_versions(workdir, &updated);
    }
    let (mut all_modified, mut lock_syncs, crates) = result?;

    let manifests = crates.update_dependencies()?;
    lock_syncs.add_crates(workdir, &manifests);
    for manifest in manifests {
        let path = workdir.join(&manifest);
        if opts.format != OutputFormat::Json && !all_modified.contains(&path) {
            ui::item(&manifest.display().to_string(), DEPENDENCIES);
        }
        all_modified.push(path);
    }
    lock_syncs.add_node(workdir, &all_modified);

    Ok((all_modified, lock_syncs.run(workdir)))
}

/// Write the new versions, and add each change to `updated`. Returns the modified paths,
/// the lock files to sync, and the crates whose dependency entries need an update.
fn write_version_files(
    workdir: &Path,
    config: &ProjectConfig,
    root_plan: &Option<RootPlan>,
    package_plans: &[PackageBumpPlan],
    updated: &mut Vec<standard_version::UpdateResult>,
) -> Result<(Vec<PathBuf>, LockSyncs, CrateVersions), VersionFileFailure> {
    let all_packages = config.resolved_packages(workdir);
    let mut all_modified: Vec<PathBuf> = Vec::new();
    let mut lock_syncs = LockSyncs::default();
    // Directories with version files of the packages.
    let mut package_dirs: Vec<PathBuf> = Vec::new();

    let mut versions = PackageVersions::default();
    for package in &all_packages {
        let plan = package_plans.iter().find(|p| p.name == package.name);
        let new_version = plan.map(|p| p.new_version.as_str());
        versions.insert(&workdir.join(&package.path), new_version);
    }
    let root_files = crate::config::find_custom_version_files(workdir, &config.version_files);
    versions.insert_configured(workdir, &root_files);
    let mut custom_files = std::collections::HashMap::new();
    for package in &all_packages {
        let plan = package_plans.iter().find(|p| p.name == package.name);
        let new_version = plan.map(|p| p.new_version.as_str());
        let dir = workdir.join(&package.path);
        let files = package.version_files.as_deref().unwrap_or_default();
        let files = if plan.is_some() {
            crate::config::resolve_custom_version_files(&dir, files)
        } else {
            crate::config::find_custom_version_files(&dir, files)
        };
        versions.insert_configured(&dir, &files);
        versions.insert_crates(&dir, &files, new_version);
        custom_files.insert(package.name.as_str(), files);
    }

    let all_dirs: Vec<PathBuf> = all_packages.iter().map(|p| workdir.join(&p.path)).collect();
    let crates = CrateVersions::read(workdir, &all_dirs);

    for plan in package_plans {
        let pkg_dir = workdir.join(&plan.path);

        let custom_files = custom_files.get(plan.name.as_str());
        let bump_result = crate::ecosystem::write_versions(
            &pkg_dir,
            &plan.new_version,
            custom_files.map_or(&[], Vec::as_slice),
            &versions,
        )?;

        updated.extend(bump_result.update_results.iter().cloned());

        all_modified.extend(bump_result.update_results.iter().map(|r| r.path.clone()));
        all_modified.extend(bump_result.modified_paths);
        let written = bump_result.update_results.iter();
        package_dirs.extend(written.filter_map(|r| Some(r.path.parent()?.to_path_buf())));
        package_dirs.push(pkg_dir);
        lock_syncs.add(&plan.path, bump_result.lock_ecosystems);
    }

    // The lock files in the root can also hold the versions of the packages.
    let used = crate::ecosystem::root_ecosystems_used_in(workdir, &package_dirs);
    lock_syncs.add("", used);

    if let Some(root) = root_plan {
        let custom_files: Vec<standard_version::CustomVersionFile> =
            crate::config::resolve_custom_version_files(workdir, &config.version_files);
        let bump_result =
            crate::ecosystem::write_versions(workdir, &root.new_version, &custom_files, &versions)?;
        updated.extend(bump_result.update_results.iter().cloned());
        all_modified.extend(bump_result.update_results.iter().map(|r| r.path.clone()));
        all_modified.extend(bump_result.modified_paths);
        lock_syncs.add("", bump_result.lock_ecosystems);
    }

    Ok((all_modified, lock_syncs, crates))
}

/// Print each file once, with its version before and after the bump. The root and a
/// package in its directory can write the same file.
fn print_versions(workdir: &Path, updated: &[standard_version::UpdateResult]) {
    for (i, first) in updated.iter().enumerate() {
        let is_same = |other: &&standard_version::UpdateResult| other.path == first.path;
        if updated[..i].iter().any(|other| is_same(&other)) {
            continue;
        }
        let last = updated.iter().rfind(is_same).unwrap_or(first);
        let path = first.path.strip_prefix(workdir).unwrap_or(&first.path);
        ui::item(
            &path.display().to_string(),
            &format!("{} \u{2192} {}", first.old_version, last.new_version),
        );
    }
}

/// Generate per-package and root changelogs. Returns additional modified paths,
/// or an exit code on failure.
fn write_changelogs(
    workdir: &Path,
    config: &ProjectConfig,
    changelog_config: &standard_changelog::ChangelogConfig,
    host: &standard_changelog::RepoHost,
    root_plan: &Option<RootPlan>,
    package_plans: &[PackageBumpPlan],
    opts: &BumpOptions,
) -> Result<Vec<PathBuf>, i32> {
    let all_packages = config.resolved_packages(workdir);
    let pkg_configs: std::collections::HashMap<&str, &PackageConfig> =
        all_packages.iter().map(|p| (p.name.as_str(), p)).collect();
    let mut paths = Vec::new();
    let mut written = Vec::new();
    let versioning = &config.versioning;

    for plan in package_plans {
        let dir = workdir.join(&plan.path);
        // The section of the root has the commits of this package too.
        let is_in_root = dir == workdir;
        if is_in_root && root_plan.is_some() {
            continue;
        }
        let pkg_changelog_path = dir.join("CHANGELOG.md");

        let pkg_cl_override = pkg_configs
            .get(plan.name.as_str())
            .and_then(|pc| pc.changelog.as_ref());
        let pkg_cl_config = config.to_package_changelog_config(pkg_cl_override);

        let prev_tag = plan.prev_version.as_ref();
        let prev_tag =
            prev_tag.map(|version| build_tag_name(&versioning.tag_template, &plan.name, version));
        let release = super::release_section::build_version_release(
            &plan.raw_commits,
            // In the file of the root, a plain version is one of the root.
            if is_in_root {
                &plan.tag_name
            } else {
                &plan.new_version
            },
            prev_tag.as_deref().map(|tag| (tag, plan.tag_name.as_str())),
            &pkg_cl_config,
        );
        let existing = read_changelog(opts, workdir, &pkg_changelog_path)?;
        let output = standard_changelog::prepend_release(&existing, &release, &pkg_cl_config, host);
        write_changelog(workdir, &pkg_changelog_path, &output, opts)?;
        written.push(&plan.tag_name);
        paths.push(pkg_changelog_path);
    }

    if let Some(root) = root_plan {
        let root_changelog_path = workdir.join("CHANGELOG.md");
        let prev_tag = root.prev_version.as_ref();
        let prev_tag = prev_tag.map(|version| format!("{}{version}", versioning.tag_prefix));
        let release = super::release_section::build_version_release(
            &root.raw_commits,
            &root.new_version,
            prev_tag.as_deref().map(|tag| (tag, root.tag.as_str())),
            changelog_config,
        );
        let existing = read_changelog(opts, workdir, &root_changelog_path)?;
        let output =
            standard_changelog::prepend_release(&existing, &release, changelog_config, host);
        write_changelog(workdir, &root_changelog_path, &output, opts)?;
        written.push(&root.tag);
        paths.push(root_changelog_path);
    }

    if opts.format != OutputFormat::Json {
        ui::blank();
        ui::info("Changelog:");
        for (path, tag) in paths.iter().zip(written) {
            let path = path.strip_prefix(workdir).unwrap_or(path);
            ui::item(
                &path.display().to_string(),
                &format!("prepended {tag} section"),
            );
        }
    }

    Ok(paths)
}

fn write_changelog(
    workdir: &Path,
    path: &Path,
    content: &str,
    opts: &BumpOptions,
) -> Result<(), i32> {
    std::fs::write(path, content).map_err(|e| {
        let name = path.strip_prefix(workdir).unwrap_or(path).display();
        let message = format!("cannot write {name}: {e}");
        machine_or_human_error(opts, "GITSTD-IO-WRITE", message, 2)
    })
}

/// Stage modified files, create a single commit, and apply tags.
fn commit_and_tag(
    dir: &Path,
    workdir: &Path,
    opts: &BumpOptions,
    root_plan: &Option<RootPlan>,
    package_plans: &[PackageBumpPlan],
    all_modified: &[PathBuf],
    all_synced_locks: &[String],
) -> Result<(), i32> {
    if opts.no_commit {
        return Ok(());
    }

    let mut paths_to_stage: Vec<String> = all_modified
        .iter()
        .filter_map(|p| {
            p.strip_prefix(workdir)
                .ok()
                .map(|r| r.to_string_lossy().into_owned())
        })
        .collect();
    for lock in all_synced_locks {
        paths_to_stage.push(lock.clone());
    }
    let stage_refs: Vec<&str> = paths_to_stage.iter().map(|s| s.as_str()).collect();
    git::stage_files(workdir, &stage_refs)
        .map_err(|e| git_failure(opts, format!("cannot stage files: {e}")))?;

    let commit_msg = build_commit_message(root_plan, package_plans);

    let flags = git::CommitFlags {
        sign: opts.sign,
        // A release can change no file.
        allow_empty: true,
        ..Default::default()
    };
    git::commit_with_flags(dir, &commit_msg, &flags)
        .map_err(|e| git_failure(opts, format!("cannot create commit: {e}")))?;

    if opts.format != OutputFormat::Json {
        ui::blank();
        ui::info(&format!("Committed: {}", commit_msg.green()));
    }

    if !opts.no_tag {
        let root_tag = root_plan
            .iter()
            .map(|root| (&root.tag, root.new_version.clone()));
        let package_tags = package_plans.iter().map(|plan| {
            (
                &plan.tag_name,
                format!("{} {}", plan.name, plan.new_version),
            )
        });
        for (tag_name, tag_msg) in root_tag.chain(package_tags) {
            if opts.sign {
                git::create_signed_tag(dir, tag_name, &tag_msg)
                    .map_err(|e| git_failure(opts, e.to_string()))?;
            } else {
                git::create_annotated_tag(dir, tag_name, &tag_msg)
                    .map_err(|e| git_failure(opts, format!("cannot create tag: {e}")))?;
            }
            if opts.format != OutputFormat::Json {
                ui::info(&format!("Tagged:    {}", tag_name.green()));
            }
        }
    }

    Ok(())
}

/// The tags of the release, in the order in which the bump creates them.
fn release_tags<'a>(
    root_plan: &'a Option<RootPlan>,
    package_plans: &'a [PackageBumpPlan],
) -> Vec<&'a str> {
    let root_tag = root_plan.iter().map(|root| root.tag.as_str());
    let package_tags = package_plans.iter().map(|plan| plan.tag_name.as_str());
    root_tag.chain(package_tags).collect()
}

/// Emit the final result as JSON, or else the push command, if there is one.
fn emit_result(
    opts: &BumpOptions,
    root_plan: &Option<RootPlan>,
    package_plans: &[PackageBumpPlan],
    all_synced_locks: Vec<String>,
    push_command: Option<String>,
) {
    if opts.format == OutputFormat::Json {
        let commit_msg = if !opts.no_commit {
            Some(build_commit_message(root_plan, package_plans))
        } else {
            None
        };
        let result = MonorepoBumpResultJson {
            metadata: ContractMetadata::current(),
            status: "applied",
            root_version: root_plan.as_ref().map(|r| r.new_version.clone()),
            root_previous_version: root_plan.as_ref().and_then(|r| r.prev_version.clone()),
            root_tag: if !opts.no_commit && !opts.no_tag {
                root_plan.as_ref().map(|r| r.tag.clone())
            } else {
                None
            },
            packages: package_plans
                .iter()
                .map(|p| PackagePlanJson {
                    name: p.name.clone(),
                    path: p.path.clone(),
                    previous_version: p.prev_version.clone(),
                    new_version: p.new_version.clone(),
                    bump_level: format!("{:?}", p.bump_level).to_lowercase(),
                    tag: p.tag_name.clone(),
                    commit_count: p.raw_commits.len(),
                    cascade_from: p.cascade_from.clone(),
                })
                .collect(),
            synced_locks: all_synced_locks,
            changelog: !opts.skip_changelog,
            commit: commit_msg,
            pushed_to: push_target(opts).map(String::from),
            dry_run: false,
        };
        println!(
            "{}",
            serde_json::to_string(&result).expect("serializable result struct")
        );
    } else {
        ui::blank();
        if let Some(command) = push_command {
            ui::info(&format!("Push with: {command}"));
        }
        ui::blank();
    }
}

/// Build the aggregated commit message for a monorepo release.
///
/// Format: `chore(release): v1.0.0, core@1.2.0, cli@0.5.0`
fn build_commit_message(root_plan: &Option<RootPlan>, package_plans: &[PackageBumpPlan]) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(root) = root_plan {
        parts.push(format!("v{}", root.new_version));
    }
    for plan in package_plans {
        parts.push(format!("{}@{}", plan.name, plan.new_version));
    }
    format!("chore(release): {}", parts.join(", "))
}

/// Print the monorepo bump plan as human-readable text.
fn print_plan_text(
    root_plan: &Option<RootPlan>,
    package_plans: &[PackageBumpPlan],
    tag_prefix: &str,
    opts: &BumpOptions,
) {
    ui::blank();

    if let Some(root) = root_plan {
        let prev = root.current_version.as_deref().unwrap_or("none");
        ui::heading(
            "Root: ",
            &format!(
                "{} (tag: {})",
                format!("{prev} \u{2192} {}", root.new_version).bold(),
                format!("{tag_prefix}{}", root.new_version).bold(),
            ),
        );
    }

    if !package_plans.is_empty() {
        ui::blank();
        ui::heading("Packages:", "");
        for plan in package_plans {
            let prev = plan.current_version.as_deref().unwrap_or("none");
            let is_pre1 = plan
                .current_version
                .as_ref()
                .and_then(|v| semver::Version::parse(v).ok())
                .is_none_or(|v| v.major == 0);
            let reason = match (&plan.cascade_from, opts.release_as.as_deref()) {
                (Some(source), _) => format!("patch — dependency cascade from {source}"),
                (None, Some(level)) => format!("forced {}", level.to_ascii_lowercase()),
                (None, None) if plan.scheme == Scheme::Patch => "patch".to_string(),
                (None, None) => bump_reason(plan.bump_level, is_pre1).to_string(),
            };
            ui::info(&format!(
                "{}: {} ({})",
                plan.name.bold(),
                format!("{prev} \u{2192} {}", plan.new_version).bold(),
                reason,
            ));
            ui::detail(&format!(
                "tag: {}  ({} commit{})",
                plan.tag_name,
                plan.raw_commits.len(),
                if plan.raw_commits.len() == 1 { "" } else { "s" },
            ));
        }
    }

    if opts.push.is_some() {
        ui::blank();
        print_planned_push(opts);
    }

    ui::blank();
}

/// Print the monorepo bump plan as JSON.
fn print_plan_json(
    root_plan: &Option<RootPlan>,
    package_plans: &[PackageBumpPlan],
    opts: &BumpOptions,
) {
    let result = MonorepoPlanJson {
        metadata: ContractMetadata::current(),
        status: "planned",
        root_version: root_plan.as_ref().map(|r| r.new_version.clone()),
        root_previous_version: root_plan.as_ref().and_then(|r| r.prev_version.clone()),
        root_tag: root_plan.as_ref().map(|r| r.tag.clone()),
        packages: package_plans
            .iter()
            .map(|p| PackagePlanJson {
                name: p.name.clone(),
                path: p.path.clone(),
                previous_version: p.prev_version.clone(),
                new_version: p.new_version.clone(),
                bump_level: format!("{:?}", p.bump_level).to_lowercase(),
                tag: p.tag_name.clone(),
                commit_count: p.raw_commits.len(),
                cascade_from: p.cascade_from.clone(),
            })
            .collect(),
        pushed_to: push_target(opts).map(String::from),
        dry_run: true,
    };
    println!(
        "{}",
        serde_json::to_string(&result).expect("serializable plan struct")
    );
}
