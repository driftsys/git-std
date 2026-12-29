//! Stops a bump in which two releases would get the same tag.

use std::collections::HashMap;
use std::path::Path;

use crate::config::ProjectConfig;

use super::BumpOptions;
use super::error::machine_or_human_error;
use super::monorepo::PackageBumpPlan;
use super::monorepo_root::RootPlan;
use super::package_tags::build_tag_name;

/// Report two packages with the same name or the same tags, and return the exit code.
/// This does not depend on which of them get a release: the tags of one would also count
/// as releases of the other one.
pub(super) fn refuse_shared_tags(
    opts: &BumpOptions,
    workdir: &Path,
    config: &ProjectConfig,
) -> Result<(), i32> {
    check_shared_tags(workdir, config)
        .map_err(|message| machine_or_human_error(opts, "GITSTD-BUMP-PLAN", message, 2))
}

/// Check package names and tag templates before planning releases.
pub(super) fn check_shared_tags(workdir: &Path, config: &ProjectConfig) -> Result<(), String> {
    if !config.monorepo {
        return Ok(());
    }
    let template = &config.versioning.tag_template;
    let packages = config.resolved_packages(workdir);
    for (index, second) in packages.iter().enumerate() {
        let tag = build_tag_name(template, &second.name, "");
        let mut earlier = packages[..index].iter();
        let Some(first) = earlier.find(|first| build_tag_name(template, &first.name, "") == tag)
        else {
            continue;
        };
        let message = if first.name == second.name {
            format!(
                "two packages have the name '{}': {} and {} (give each package its own name)",
                first.name, first.path, second.path
            )
        } else {
            format!(
                "the packages '{}' ({}) and '{}' ({}) would have the same tags: \
                 tag_template \"{template}\" needs {{name}}",
                first.name, first.path, second.name, second.path
            )
        };
        return Err(message);
    }
    Ok(())
}

/// Report two of the planned releases with the same tag, and return the exit code. A bump
/// that creates no tag can go on.
pub(super) fn refuse_equal_tags(
    opts: &BumpOptions,
    root: Option<&RootPlan>,
    packages: &[PackageBumpPlan],
) -> Result<(), i32> {
    if opts.no_tag || opts.no_commit {
        return Ok(());
    }
    let root = root.map(|plan| ("the root".to_string(), &plan.tag));
    let packages = packages
        .iter()
        .map(|plan| (format!("the package '{}'", plan.name), &plan.tag_name));
    let mut releases = HashMap::new();
    for (second, tag) in root.into_iter().chain(packages) {
        if let Some(first) = releases.insert(tag, second.clone()) {
            let message = format!(
                "{first} and {second} would both get the tag '{tag}' \
                 (change versioning.tag_template or versioning.tag_prefix)"
            );
            return Err(machine_or_human_error(opts, "GITSTD-BUMP-PLAN", message, 2));
        }
    }
    Ok(())
}
