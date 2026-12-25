use standard_changelog::VersionRelease;
use yansi::Paint;

use std::path::PathBuf;

use crate::app::OutputFormat;
use crate::config::ProjectConfig;
use crate::contract::ContractMetadata;
use crate::ecosystem::PackageVersions;
use crate::git;
use crate::ui;

use super::error::{
    lifecycle_failure, machine_or_human_error, plan_diverged, read_changelog, refuse_existing_tag,
    version_file_failure,
};
use super::lifecycle::run_lifecycle_hook;
use super::push::{
    print_planned_push, push_release, push_target, refuse_submodule_only_push, release_push_command,
};
use super::result::{BumpResultJson, UpdatedFileJson};
use super::version_facts::collect_version_facts;
use super::version_files::{DEPENDENCIES, VersionFiles};
use super::{BumpOptions, FinalizeContext};

/// Build a `VersionRelease` from raw commits for changelog generation.
///
/// The release always exists: a version with no visible commits gets a
/// maintenance note instead of being skipped.
pub(super) fn build_version_release(
    commits: &[(String, String)],
    version: &str,
    prev_tag: Option<&str>,
    config: &standard_changelog::ChangelogConfig,
) -> VersionRelease {
    let mut release = super::super::changelog::build_tagged_release_from_commits(
        commits, version, prev_tag, config,
    );

    // Use today's date.
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    release.date = standard_changelog::format_date(secs);

    release
}

/// Shared finalize logic for both semver and calver bump paths.
///
/// Handles workdir resolution, custom version files, dry-run output,
/// version file updates, changelog generation, commit creation, and tagging.
pub(super) fn finalize_bump(
    dir: &std::path::Path,
    config: &ProjectConfig,
    opts: &BumpOptions,
    ctx: &FinalizeContext<'_>,
) -> i32 {
    let tag_prefix = &config.versioning.tag_prefix;
    let new_version = &ctx.new_version;

    let workdir = match git::workdir(dir) {
        Ok(w) => w,
        Err(_) => {
            return machine_or_human_error(
                opts,
                "GITSTD-GIT-OPERATION",
                "bare repository not supported",
                2,
            );
        }
    };
    let workdir = workdir.as_path();
    if let Err(code) = refuse_submodule_only_push(dir, opts) {
        return code;
    }

    let custom_files: Vec<standard_version::CustomVersionFile> =
        crate::config::resolve_custom_version_files(workdir, &config.version_files);
    let version_files = VersionFiles::plan(workdir, &custom_files, new_version);
    let detected = &version_files.detected;
    let lock_files = version_files.lock_files(workdir);
    let changelog_after = match planned_changelog(dir, workdir, config, opts, ctx) {
        Ok(content) => content,
        Err(code) => return code,
    };
    let has_changelog = changelog_after.is_some();
    let canonical = ctx.prev_version.unwrap_or(new_version);
    let facts = collect_version_facts(workdir, canonical, detected);
    let mut contract = match super::contract::build_contract(
        workdir,
        config,
        opts,
        new_version,
        &version_files,
        &lock_files,
        changelog_after.as_deref().map(str::as_bytes),
    ) {
        Ok(contract) => contract,
        Err(error) => return machine_or_human_error(opts, "GITSTD-BUMP-PLAN", error, 2),
    };

    if let Some(expected) = &opts.expect_plan
        && expected != &contract.plan_id
    {
        return plan_diverged(opts, expected, &contract.plan_id);
    }

    let tag_name = format!("{tag_prefix}{new_version}");
    if let Err(code) = refuse_existing_tag(dir, opts, [tag_name.as_str()]) {
        return code;
    }

    // --- Dry run: print plan and exit ---
    if opts.dry_run {
        if opts.format == OutputFormat::Json {
            let result = BumpResultJson {
                metadata: ContractMetadata::current(),
                status: "planned",
                contract,
                version: new_version.clone(),
                previous_version: ctx.prev_version.map(String::from),
                tag: if !opts.no_commit && !opts.no_tag {
                    Some(format!("{tag_prefix}{new_version}"))
                } else {
                    None
                },
                updated_files: detected
                    .iter()
                    .map(|f| UpdatedFileJson {
                        path: f
                            .path
                            .strip_prefix(workdir)
                            .unwrap_or(&f.path)
                            .display()
                            .to_string(),
                        old_version: f.old_version.clone(),
                        new_version: new_version.clone(),
                    })
                    .chain(version_files.only_dependencies().map(|(manifest, _)| {
                        UpdatedFileJson::only_dependencies(manifest, new_version)
                    }))
                    .collect(),
                synced_locks: lock_files
                    .iter()
                    .filter(|lock| !git::is_ignored(workdir, lock))
                    .cloned()
                    .collect(),
                changelog: has_changelog,
                commit: if !opts.no_commit {
                    Some(format!("chore(release): {new_version}"))
                } else {
                    None
                },
                pushed_to: push_target(opts).map(String::from),
                version_observations: facts.observations,
                version_mismatches: facts.mismatches,
                commit_oid: None,
                tag_oid: None,
                dry_run: true,
            };
            println!("{}", serde_json::to_string(&result).unwrap());
            return 0;
        }

        ui::blank();

        if detected.is_empty() && version_files.only_dependencies().next().is_none() {
            ui::info("No version files detected");
        } else {
            ui::info("Would update:");
            for f in detected {
                let rel = f.path.strip_prefix(workdir).unwrap_or(&f.path).display();
                ui::item(
                    &rel.to_string(),
                    &format!("{} \u{2192} {new_version}", f.old_version),
                );
            }
            for (manifest, _) in version_files.only_dependencies() {
                ui::item(manifest, DEPENDENCIES);
            }
        }
        for lock_file in &lock_files {
            ui::item("Would sync:", lock_file);
        }

        if has_changelog {
            ui::info(&format!(
                "Would update: CHANGELOG.md         prepend {tag_prefix}{new_version} section"
            ));
        }

        if !opts.no_commit {
            ui::info(&format!("Would commit: chore(release): {new_version}"));
        }

        if !opts.no_commit && !opts.no_tag {
            ui::info(&format!("Would tag:    {tag_prefix}{new_version}"));
        }

        print_planned_push(opts);

        ui::blank();
        return 0;
    }

    // --- Actual execution ---

    if let Err(code) = run_lifecycle_hook("pre-bump", &[], opts.format) {
        return lifecycle_failure(opts, "pre-bump", code);
    }

    // A pre-bump hook is opaque and may have changed a declared input. Recheck
    // a guarded apply before git-std performs its own writes.
    if opts.expect_plan.is_some() {
        let current_files = VersionFiles::plan(workdir, &custom_files, new_version);
        let current_locks = current_files.lock_files(workdir);
        let current = match super::contract::build_contract(
            workdir,
            config,
            opts,
            new_version,
            &current_files,
            &current_locks,
            changelog_after.as_deref().map(str::as_bytes),
        ) {
            Ok(contract) => contract,
            Err(error) => return machine_or_human_error(opts, "GITSTD-BUMP-PLAN", error, 2),
        };
        let expected = opts.expect_plan.as_deref().expect("checked above");
        if current.plan_id != expected {
            return plan_diverged(opts, expected, &current.plan_id);
        }
        contract = current;
    }

    // Update all detected version files and sync ecosystem lock files.
    let crates = crate::ecosystem::CrateVersions::read(workdir, &[]);
    let bump_result = match crate::ecosystem::write_versions(
        workdir,
        new_version,
        &custom_files,
        &PackageVersions::default(),
    ) {
        Ok(result) => result,
        Err(failure) => return version_file_failure(opts, workdir, &failure),
    };
    let version_results = bump_result.update_results;
    let mut extra_modified = bump_result.modified_paths;
    let changed_dependencies = match crates.update_dependencies() {
        Ok(manifests) => manifests,
        Err(failure) => return version_file_failure(opts, workdir, &failure),
    };
    extra_modified.extend(changed_dependencies.iter().map(|m| workdir.join(m)));
    let mut lock_syncs = crate::ecosystem::LockSyncs::default();
    lock_syncs.add("", bump_result.lock_ecosystems);
    lock_syncs.add_crates(workdir, &changed_dependencies);
    let synced_locks = lock_syncs.run(workdir);

    if let Err(code) = run_lifecycle_hook("post-version", &[new_version], opts.format) {
        return lifecycle_failure(opts, "post-version", code);
    }

    // Generate/update changelog.
    if let Some(output) = &changelog_after {
        let changelog_path = workdir.join("CHANGELOG.md");
        // A hook can make the file unreadable after the first check.
        if let Err(code) = read_changelog(opts, workdir, &changelog_path) {
            return code;
        }
        if let Err(e) = std::fs::write(&changelog_path, output) {
            return machine_or_human_error(
                opts,
                "GITSTD-IO-WRITE",
                format!("cannot write CHANGELOG.md: {e}"),
                2,
            );
        }
    }

    // Print updated files.
    let is_written = |manifest: &PathBuf| {
        let path = workdir.join(manifest);
        version_results.iter().any(|result| result.path == path)
    };
    let only_dependencies: Vec<&PathBuf> = changed_dependencies
        .iter()
        .filter(|m| !is_written(m))
        .collect();
    if !(version_results.is_empty() && only_dependencies.is_empty())
        && opts.format != OutputFormat::Json
    {
        ui::blank();
        ui::info("Updated:");
        for r in &version_results {
            let rel = r.path.strip_prefix(workdir).unwrap_or(&r.path).display();
            ui::item(
                &rel.to_string(),
                &format!("{} \u{2192} {}", r.old_version, r.new_version),
            );
            if let Some(ref extra) = r.extra {
                ui::item("", extra);
            }
        }
        for manifest in &only_dependencies {
            ui::item(&manifest.display().to_string(), DEPENDENCIES);
        }
    }

    if has_changelog && opts.format != OutputFormat::Json {
        ui::blank();
        ui::info("Changelog:");
        ui::item(
            "CHANGELOG.md",
            &format!("prepended {tag_prefix}{new_version} section"),
        );
    }

    // post-changelog hook: runs after CHANGELOG.md is written, before staging/commit.
    if has_changelog && let Err(code) = run_lifecycle_hook("post-changelog", &[], opts.format) {
        return lifecycle_failure(opts, "post-changelog", code);
    }

    // Create commit.
    if !opts.no_commit {
        let mut rel_paths: Vec<String> = version_results
            .iter()
            .filter_map(|r| {
                r.path
                    .strip_prefix(workdir)
                    .ok()
                    .map(|p| p.to_string_lossy().into_owned())
            })
            .collect();
        // Include files modified by ecosystem CLI tools.
        for p in &extra_modified {
            if let Ok(rel) = p.strip_prefix(workdir) {
                rel_paths.push(rel.to_string_lossy().into_owned());
            }
        }
        let mut paths_to_stage: Vec<&str> = rel_paths.iter().map(|s| s.as_str()).collect();
        if has_changelog {
            paths_to_stage.push("CHANGELOG.md");
        }
        // Stage the synced lock files, without those that Git ignores.
        for lock in &synced_locks {
            paths_to_stage.push(lock.as_str());
        }

        if let Err(e) = git::stage_files(workdir, &paths_to_stage) {
            return machine_or_human_error(
                opts,
                "GITSTD-GIT-OPERATION",
                format!("cannot stage files: {e}"),
                2,
            );
        }

        let commit_msg = format!("chore(release): {new_version}");

        let flags = git::CommitFlags {
            sign: opts.sign,
            // The version files can have the version of a first release already.
            allow_empty: opts.first_release && ctx.prev_version.is_none(),
            ..Default::default()
        };
        if let Err(e) = git::commit_with_flags(workdir, &commit_msg, &flags) {
            return machine_or_human_error(
                opts,
                "GITSTD-GIT-OPERATION",
                format!("cannot create commit: {e}"),
                2,
            );
        }

        ui::blank();
        if opts.format != OutputFormat::Json {
            ui::info(&format!("Committed: {}", commit_msg.green()));
        }
    }

    // Create annotated tag.
    if !opts.no_commit && !opts.no_tag {
        let tag_msg = new_version.to_string();

        if opts.sign {
            if let Err(e) = git::create_signed_tag(dir, &tag_name, &tag_msg) {
                return machine_or_human_error(opts, "GITSTD-GIT-OPERATION", e.to_string(), 2);
            }
        } else if let Err(e) = git::create_annotated_tag(dir, &tag_name, &tag_msg) {
            return machine_or_human_error(
                opts,
                "GITSTD-GIT-OPERATION",
                format!("cannot create tag: {e}"),
                2,
            );
        }

        if opts.format != OutputFormat::Json {
            ui::info(&format!("Tagged:    {}", tag_name.green()));
        }
    }

    if let Err(code) = push_release(dir, opts, &[&format!("{tag_prefix}{new_version}")]) {
        return code;
    }

    // The hook can check out another branch.
    let push_command = release_push_command(dir, opts, &[&format!("{tag_prefix}{new_version}")]);

    // post-bump hook: runs after commit+tag are created (and after push if --push).
    // Skipped when --no-commit is set (nothing was committed or tagged).
    if !opts.no_commit
        && let Err(code) = run_lifecycle_hook("post-bump", &[], opts.format)
    {
        return lifecycle_failure(opts, "post-bump", code);
    }

    if opts.format == OutputFormat::Json {
        let tag_name = if !opts.no_commit && !opts.no_tag {
            Some(format!("{tag_prefix}{new_version}"))
        } else {
            None
        };
        let commit_msg = if !opts.no_commit {
            Some(format!("chore(release): {new_version}"))
        } else {
            None
        };
        let result = BumpResultJson {
            metadata: ContractMetadata::current(),
            status: "applied",
            contract,
            version: new_version.clone(),
            previous_version: ctx.prev_version.map(String::from),
            tag: tag_name,
            updated_files: version_results
                .iter()
                .map(|r| UpdatedFileJson {
                    path: r
                        .path
                        .strip_prefix(workdir)
                        .unwrap_or(&r.path)
                        .display()
                        .to_string(),
                    old_version: r.old_version.clone(),
                    new_version: r.new_version.clone(),
                })
                .chain(only_dependencies.iter().map(|manifest| {
                    UpdatedFileJson::only_dependencies(&manifest.to_string_lossy(), new_version)
                }))
                .collect(),
            synced_locks: synced_locks.clone(),
            changelog: has_changelog,
            commit: commit_msg,
            pushed_to: push_target(opts).map(String::from),
            version_observations: facts.observations,
            version_mismatches: facts.mismatches,
            commit_oid: (!opts.no_commit).then(|| git::head_oid(dir).ok()).flatten(),
            tag_oid: if !opts.no_commit && !opts.no_tag {
                git::resolve_rev(dir, &format!("{tag_prefix}{new_version}")).ok()
            } else {
                None
            },
            dry_run: false,
        };
        println!("{}", serde_json::to_string(&result).unwrap());
    } else {
        ui::blank();
        if let Some(command) = push_command {
            ui::info(&format!("Push with: {command}"));
        }
        ui::blank();
    }

    0
}

fn planned_changelog(
    dir: &std::path::Path,
    workdir: &std::path::Path,
    config: &ProjectConfig,
    opts: &BumpOptions,
    ctx: &FinalizeContext<'_>,
) -> Result<Option<String>, i32> {
    if opts.skip_changelog {
        return Ok(None);
    }
    let changelog_config = config.to_changelog_config();
    let release = build_version_release(
        ctx.raw_commits,
        &ctx.new_version,
        ctx.prev_version,
        &changelog_config,
    );
    let existing = read_changelog(opts, workdir, &workdir.join("CHANGELOG.md"))?;
    Ok(Some(standard_changelog::prepend_release(
        &existing,
        &release,
        &changelog_config,
        &git::detect_host(dir),
    )))
}
