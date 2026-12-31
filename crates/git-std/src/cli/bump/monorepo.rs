//! Per-package version planning for monorepo workspaces.

mod cascade;
mod changelogs;
mod commit;
mod finalize;
mod output;
mod package;
mod versions;

use self::cascade::apply_cascade;
use self::finalize::finalize_monorepo_bump;
use self::output::print_plan_json;
use self::output::print_plan_text;
use self::package::plan_package;
use super::BumpOptions;
use super::current_version::check_release_paths;
use super::error::{
    git_failure, machine_or_human_error, read_changelog, refuse_existing_tag, version_file_failure,
};
use super::monorepo_options::refused_level;
use super::monorepo_root::plan_root;
use super::package_tags::{find_latest_package_tag, package_release_tags};
use super::push::refuse_submodule_only_push;
use super::renamed_packages::refuse_renamed_packages;
use super::result::print_skipped;
use super::shared_tags::refuse_equal_tags;
use super::shared_version_file::refuse_shared_version_file;
use crate::app::OutputFormat;
use crate::config::deps;
use crate::config::{PackageConfig, ProjectConfig, Scheme};
use crate::git;
use crate::ui;
use std::path::Path;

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

    let all_packages = match super::require_packages(&workdir, config) {
        Ok(packages) => packages,
        Err(message) => return machine_or_human_error(opts, "GITSTD-BUMP-PLAN", message, 2),
    };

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

    if let Err(code) = refuse_shared_version_file(&workdir, config, opts, &package_plans) {
        return code;
    }

    if let Err(code) = refuse_equal_tags(dir, opts, root_plan.as_ref(), &package_plans) {
        return code;
    }
    let root_tag = root_plan.iter().map(|plan| plan.tag.as_str());
    let package_tags = package_plans.iter().map(|plan| plan.tag_name.as_str());
    if let Err(code) = refuse_existing_tag(dir, opts, root_tag.chain(package_tags)) {
        return code;
    }

    let versions: Vec<_> = package_plans
        .iter()
        .map(|plan| {
            (
                plan.name.as_str(),
                plan.current_version.as_deref(),
                plan.new_version.as_str(),
            )
        })
        .collect();
    if let Err(failure) = super::current_version::check_pattern_writes(
        &workdir,
        config,
        &versions,
        root_plan
            .as_ref()
            .map(|plan| (plan.current_version.as_deref(), plan.new_version.as_str())),
    ) {
        return version_file_failure(opts, &workdir, &failure);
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
