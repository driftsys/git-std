use super::PackageBumpPlan;
use super::changelogs::write_changelogs;
use super::commit::commit_and_tag;
use super::commit::release_tags;
use super::output::emit_result;
use super::versions::write_versions;
use crate::cli::bump::BumpOptions;
use crate::cli::bump::current_version::{check_release_paths, released_files};
use crate::cli::bump::error::{lifecycle_failure, version_file_failure};
use crate::cli::bump::lifecycle::run_lifecycle_hook;
use crate::cli::bump::monorepo_root::RootPlan;
use crate::cli::bump::push::{push_release, release_push_command};
use crate::cli::bump::shared_tags::refuse_shared_tags;
use crate::config::ProjectConfig;
use crate::git;
use std::path::Path;

// ── Finalize (actual apply) ─────────────────────────────────────────

/// Execute the monorepo bump: write version files, generate changelogs,
/// create a single commit, and apply multiple tags.
///
/// Each lifecycle hook runs once for the whole bump, at the same point as in a
/// single-package bump.
pub(super) fn finalize_monorepo_bump(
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
