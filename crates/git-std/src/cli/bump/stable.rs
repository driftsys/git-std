use yansi::Paint;

use crate::config::{self, ProjectConfig};
use crate::git;
use crate::ui;

use super::apply::finalize_bump;
use super::current_version::{check_project_paths, latest_release, project_version};
use super::error::{read_changelog, refuse_existing_tag, version_file_failure};
use super::push::{
    needs_push_command, print_planned_push, push_command, push_target, refuse_submodule_only_push,
};
use super::stable_config::with_patch_scheme;
use super::{BumpOptions, FinalizeContext};

/// Run the bump subcommand in stable-branch mode.
pub(super) fn run_stable(config: &ProjectConfig, opts: &BumpOptions) -> i32 {
    use crate::config::Scheme;

    if config.scheme == Scheme::Calver {
        ui::error("--stable is not supported with scheme = \"calver\"");
        return 1;
    }

    let dir = std::path::Path::new(".");

    let tag_prefix = &config.versioning.tag_prefix;

    let current_version = match latest_release(dir, config) {
        Ok(Some((oid, ver))) => Some((oid, ver)),
        Ok(None) => None,
        Err(e) => {
            ui::error(&e.to_string());
            return 1;
        }
    };

    if let Err(code) =
        super::history::check_project(dir, opts, config, "HEAD", current_version.as_ref())
    {
        return code;
    }
    let cur_ver = current_version
        .as_ref()
        .map(|(_, v)| v.clone())
        .or_else(|| project_version(dir, config))
        .unwrap_or_else(|| semver::Version::new(0, 0, 0));

    let stable_branch_name = match &opts.stable {
        Some(Some(name)) => name.clone(),
        _ => format!("stable-v{}.{}", cur_ver.major, cur_ver.minor),
    };

    match git::branch_exists(dir, &stable_branch_name) {
        Ok(true) => {
            ui::error(&format!("branch '{stable_branch_name}' already exists"));
            return 1;
        }
        Ok(false) => {}
        Err(e) => {
            ui::error(&format!("cannot check branch: {e}"));
            return 1;
        }
    }

    let original_branch = match git::current_branch(dir) {
        Ok(name) if name == "HEAD" => {
            ui::error("cannot use --stable without a branch: check out a branch first");
            return 1;
        }
        Ok(name) => name,
        Err(e) => {
            ui::error(&format!("cannot resolve HEAD: {e}"));
            return 1;
        }
    };

    let new_version = if opts.minor {
        semver::Version::new(cur_ver.major, cur_ver.minor + 1, 0)
    } else {
        semver::Version::new(cur_ver.major + 1, 0, 0)
    };

    let bump_kind = if opts.minor { "minor" } else { "major" };

    if super::crosses_first_major_boundary(&cur_ver, &new_version) && !opts.first_major_release {
        ui::error(&format!(
            "advancing to {new_version} would promote from 0.x to a stable major version \u{2014} \
             this is a deliberate API-stability commitment, not a routine bump \
             (re-run with --first-major-release to confirm)"
        ));
        return 1;
    }

    let workdir = match git::workdir(dir) {
        Ok(w) => w,
        Err(_) => {
            ui::error("bare repository not supported");
            return 1;
        }
    };

    if let Err(code) = refuse_submodule_only_push(dir, opts) {
        return code;
    }

    // The later bump of the original branch needs this version and this file.
    let tag_name = format!("{tag_prefix}{new_version}");
    if let Err(code) = refuse_existing_tag(dir, opts, [tag_name.as_str()]) {
        return code;
    }
    if let Err(failure) = check_project_paths(&workdir, config) {
        return version_file_failure(opts, &workdir, &failure);
    }
    let custom_files = config::find_custom_version_files(&workdir, &config.version_files);
    if let Err(failure) = crate::ecosystem::check_pattern_writes(
        &workdir,
        &custom_files,
        &super::current_version::project_files(&workdir, config),
        Some(&cur_ver.to_string()),
        &new_version.to_string(),
    ) {
        return version_file_failure(opts, &workdir, &failure);
    }
    if !opts.skip_changelog
        && let Err(code) = read_changelog(opts, &workdir, &workdir.join("CHANGELOG.md"))
    {
        return code;
    }

    let config_path = workdir.join(".git-std.toml");
    // The commit on the stable branch must contain the change of this file.
    let cause = if config_path.is_symlink() {
        Some("symbolic link")
    } else if git::is_ignored(&workdir, ".git-std.toml") {
        Some("Git ignores the file")
    } else {
        None
    };
    if let Some(cause) = cause {
        ui::error(&format!("cannot update .git-std.toml: {cause}"));
        return 2;
    }
    // `main` has read the file already, so these fail only if it changed since.
    let existing = match config::read(&workdir) {
        Ok(content) => content.unwrap_or_default(),
        Err(message) => {
            ui::error(&message);
            return 2;
        }
    };
    let config_content = match with_patch_scheme(&existing) {
        Ok(content) => content,
        Err(e) => {
            ui::error(&format!("invalid .git-std.toml: {e}"));
            return 2;
        }
    };

    let remote = opts
        .push
        .clone()
        .unwrap_or_else(|| git::push_remote(dir, Some(&original_branch)));
    let push_stable = push_command(&remote, Some(&stable_branch_name), &[]);

    if opts.dry_run {
        ui::blank();
        ui::info("Would create stable branch:");
        ui::item("Branch:", &stable_branch_name);
        ui::item("Scheme:", "patch (patch-only bumps)");
        ui::blank();
        ui::info(&format!(
            "Would commit: chore(release): stabilize v{}.{}",
            cur_ver.major, cur_ver.minor,
        ));
        ui::blank();
        ui::info(&format!("Would advance {original_branch}:"));
        ui::detail(&format!(
            "{} ({bump_kind})",
            format!("{cur_ver} \u{2192} {new_version}").bold(),
        ));
        ui::blank();
        ui::info(&format!("Would commit: chore(release): {new_version}"));
        ui::info(&format!("Would tag:    {tag_prefix}{new_version}"));
        ui::blank();
        print_planned_push(opts);
        ui::info("Push with:");
        ui::item("", &push_stable);
        if needs_push_command(opts) {
            let release = push_command(&remote, Some(&original_branch), &[&tag_name]);
            ui::item("", &release);
        }
        ui::blank();
        return 0;
    }

    // --- Actual execution ---

    if let Err(e) = git::create_branch(dir, &stable_branch_name) {
        ui::error(&format!("cannot create branch: {e}"));
        return 1;
    }

    if let Err(e) = git::checkout_branch(dir, &stable_branch_name) {
        ui::error(&format!("cannot checkout branch: {e}"));
        return 1;
    }

    if let Err(e) = std::fs::write(&config_path, &config_content) {
        ui::error(&format!("cannot write .git-std.toml: {e}"));
        return 1;
    }

    if let Err(e) = git::stage_files(&workdir, &[".git-std.toml"]) {
        ui::error(&format!("cannot stage files: {e}"));
        return 1;
    }

    let stabilize_msg = format!(
        "chore(release): stabilize v{}.{}",
        cur_ver.major, cur_ver.minor
    );

    let flags = git::CommitFlags {
        // The configuration can have the patch scheme already.
        allow_empty: true,
        ..Default::default()
    };
    if let Err(e) = git::commit_with_flags(dir, &stabilize_msg, &flags) {
        ui::error(&format!("cannot create commit: {e}"));
        return 1;
    }

    ui::blank();
    ui::info("Stable branch created:");
    ui::item("Branch:", &stable_branch_name);
    ui::item("Scheme:", "patch (patch-only bumps)");
    ui::blank();
    ui::info(&format!("Committed: {}", stabilize_msg.green()));

    if let Err(e) = git::checkout_branch(dir, &original_branch) {
        ui::error(&format!("cannot checkout branch '{original_branch}': {e}"));
        return 1;
    }

    ui::blank();
    ui::info(&format!("Advancing {original_branch}:"));
    ui::detail(&format!(
        "{} ({bump_kind})",
        format!("{cur_ver} \u{2192} {new_version}").bold(),
    ));

    let head_oid = match git::head_oid(dir) {
        Ok(oid) => oid,
        Err(e) => {
            ui::error(&format!("cannot resolve HEAD: {e}"));
            return 1;
        }
    };

    let tag_oid = current_version.as_ref().map(|(oid, _)| oid.as_str());
    let raw_commits = match git::walk_commits(dir, &head_oid, tag_oid) {
        Ok(c) => c,
        Err(e) => {
            ui::error(&e.to_string());
            return 1;
        }
    };

    let prev_ver_str = current_version.as_ref().map(|(_, v)| v.to_string());

    let ctx = FinalizeContext {
        new_version: new_version.to_string(),
        prev_version: prev_ver_str.as_deref(),
        raw_commits: &raw_commits,
    };

    let exit = finalize_bump(dir, config, opts, &ctx);
    // After a failed push, the release exists and the stable branch is not pushed yet.
    let has_failed_push = push_target(opts).is_some()
        && git::resolve_rev(dir, &format!("refs/tags/{tag_name}")).is_ok();
    if exit == 0 || has_failed_push {
        ui::info(&format!("Push stable: {push_stable}"));
        ui::blank();
    }

    exit
}
