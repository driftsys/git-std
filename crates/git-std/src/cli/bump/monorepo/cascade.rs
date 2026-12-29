use super::PackageBumpPlan;
use super::package::calver_failure;
use super::package::next_semver;
use crate::cli::bump::BumpOptions;
use crate::cli::bump::current_version::package_version;
use crate::cli::bump::package_tags::{
    PackageTags, build_tag_name, find_latest_calver_package_tag, find_latest_package_tag,
    resolve_scheme,
};
use crate::config::deps::DependencyGraph;
use crate::config::{PackageConfig, ProjectConfig, Scheme};
use std::collections::HashSet;
use std::path::Path;

/// Apply dependency cascade: when a package bumps, its dependents get at
/// least a patch bump. Iterates until stable (transitive cascade).
/// Returns the exit code of a reported error.
pub(super) fn apply_cascade(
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
    let date = crate::cli::bump::detect::today_calver_date();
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
