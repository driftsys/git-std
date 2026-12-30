use yansi::Paint;

use crate::app::OutputFormat;
use crate::config::ProjectConfig;
use crate::git;
use crate::ui;

use super::apply::finalize_bump;
use super::current_version::{latest_release, project_version};
use super::error::machine_or_human_error;
use super::plan::parse_release_level;
use super::{BumpOptions, FinalizeContext};

/// Compute the next release for the patch-only scheme.
pub(in crate::cli) fn next_patch(current: &semver::Version) -> Result<semver::Version, String> {
    let patch = current
        .patch
        .checked_add(1)
        .ok_or_else(|| format!("cannot increase the patch number of {current}"))?;
    Ok(semver::Version::new(current.major, current.minor, patch))
}

fn release_as_error(value: &str) -> Option<&'static str> {
    match parse_release_level(value) {
        Some(standard_version::BumpLevel::Patch) => None,
        Some(_) => {
            Some("patch-only scheme does not support --release-as minor or --release-as major")
        }
        None => Some("--release-as <version> is not supported with scheme = \"patch\""),
    }
}

/// Run the bump subcommand in patch-only mode.
pub(super) fn run_patch(config: &ProjectConfig, opts: &BumpOptions) -> i32 {
    if opts.prerelease.is_some() {
        return machine_or_human_error(
            opts,
            "GITSTD-INVALID-ARGUMENT",
            "--prerelease is not supported with scheme = \"patch\"",
            2,
        );
    }

    if let Some(message) = opts.release_as.as_deref().and_then(release_as_error) {
        return machine_or_human_error(opts, "GITSTD-INVALID-ARGUMENT", message, 2);
    }

    let dir = std::path::Path::new(".");

    let current_version = match latest_release(dir, config) {
        Ok(Some((oid, ver))) => Some((oid, ver)),
        Ok(None) => None,
        Err(e) => {
            return machine_or_human_error(opts, "GITSTD-GIT-OPERATION", e.to_string(), 2);
        }
    };

    let head_oid = match git::head_oid(dir) {
        Ok(oid) => oid,
        Err(e) => {
            return machine_or_human_error(
                opts,
                "GITSTD-GIT-OPERATION",
                format!("cannot resolve HEAD: {e}"),
                2,
            );
        }
    };

    if let Err(code) =
        super::history::check_project(dir, opts, config, &head_oid, current_version.as_ref())
    {
        return code;
    }
    let tag_oid = current_version.as_ref().map(|(oid, _)| oid.as_str());
    let raw_commits = match git::walk_commits(dir, &head_oid, tag_oid) {
        Ok(c) => c,
        Err(e) => {
            return machine_or_human_error(opts, "GITSTD-GIT-OPERATION", e.to_string(), 2);
        }
    };

    let is_current_version_requested = opts.first_release && opts.release_as.is_none();
    let is_initial_release = is_current_version_requested && current_version.is_none();
    let has_breaking = raw_commits
        .iter()
        .filter_map(|(_, msg)| standard_commit::parse(msg).ok())
        .any(|c| c.is_breaking);

    if has_breaking && !opts.force && !is_initial_release {
        return machine_or_human_error(
            opts,
            "GITSTD-BUMP-POLICY",
            "breaking change not allowed on patch-only branch (use --force to override)",
            1,
        );
    }

    let cur_ver = current_version
        .as_ref()
        .map(|(_, v)| v.clone())
        .or_else(|| project_version(dir, config))
        .unwrap_or_else(|| semver::Version::new(0, 0, 0));

    let (new_version, reason) = if is_current_version_requested {
        (cur_ver.clone(), "first release")
    } else {
        match next_patch(&cur_ver) {
            Ok(next) => (next, "patch"),
            Err(e) => return machine_or_human_error(opts, "GITSTD-BUMP-POLICY", e, 1),
        }
    };

    if opts.format != OutputFormat::Json {
        ui::blank();
        ui::info(&format!(
            "{} ({reason})",
            format!("{cur_ver} \u{2192} {new_version}").bold(),
        ));
    }

    let prev_ver_str = current_version.as_ref().map(|(_, v)| v.to_string());

    let new_version_str = new_version.to_string();

    let ctx = FinalizeContext {
        new_version: new_version_str,
        prev_version: prev_ver_str.as_deref(),
        raw_commits: &raw_commits,
    };

    finalize_bump(dir, config, opts, &ctx)
}

#[cfg(test)]
mod tests {
    use super::release_as_error;

    #[test]
    fn only_patch_is_accepted_regardless_of_case() {
        assert_eq!(release_as_error("PaTcH"), None);
        assert_eq!(
            release_as_error("MaJoR"),
            Some("patch-only scheme does not support --release-as minor or --release-as major")
        );
        assert_eq!(
            release_as_error("1.0.7"),
            Some("--release-as <version> is not supported with scheme = \"patch\"")
        );
    }
}
