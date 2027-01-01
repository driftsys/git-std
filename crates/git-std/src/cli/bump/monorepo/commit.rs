use super::PackageBumpPlan;
use crate::app::OutputFormat;
use crate::cli::bump::BumpOptions;
use crate::cli::bump::error::git_failure;
use crate::cli::bump::monorepo_root::RootPlan;
use crate::git;
use crate::ui;
use std::path::{Path, PathBuf};
use yansi::Paint;

/// Stage modified files, create a single commit, and apply tags.
pub(super) fn commit_and_tag(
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
    crate::cli::bump::unreleased_changes::stage(workdir, &stage_refs)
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

    crate::cli::bump::unreleased_changes::warn(workdir);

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
pub(super) fn release_tags<'a>(
    root_plan: &'a Option<RootPlan>,
    package_plans: &'a [PackageBumpPlan],
) -> Vec<&'a str> {
    let root_tag = root_plan.iter().map(|root| root.tag.as_str());
    let package_tags = package_plans.iter().map(|plan| plan.tag_name.as_str());
    root_tag.chain(package_tags).collect()
}

/// Build the aggregated commit message for a monorepo release.
///
/// Format: `chore(release): v1.0.0, core@1.2.0, cli@0.5.0`
pub(super) fn build_commit_message(
    root_plan: &Option<RootPlan>,
    package_plans: &[PackageBumpPlan],
) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(root) = root_plan {
        parts.push(format!("v{}", root.new_version));
    }
    for plan in package_plans {
        parts.push(format!("{}@{}", plan.name, plan.new_version));
    }
    format!("chore(release): {}", parts.join(", "))
}
