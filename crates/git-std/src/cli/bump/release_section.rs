//! The changelog section of the release that a bump makes.

use standard_changelog::VersionRelease;

use crate::config::ProjectConfig;
use crate::git;

use super::error::read_changelog;
use super::{BumpOptions, FinalizeContext};

/// Build a `VersionRelease` from raw commits for changelog generation.
///
/// The release always exists: a version with no visible commits gets a
/// maintenance note instead of being skipped.
pub(super) fn build_version_release(
    commits: &[(String, String)],
    version: &str,
    compare: Option<(&str, &str)>,
    config: &standard_changelog::ChangelogConfig,
) -> VersionRelease {
    let mut release = super::super::changelog::build_tagged_release_from_commits(
        commits, version, compare, config,
    );

    // Use today's date.
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    release.date = standard_changelog::format_date(secs);

    release
}

/// The changelog with the section of the new release. `None` if the bump skips it.
pub(super) fn planned_changelog(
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
    let tag = |version: &str| format!("{}{version}", config.versioning.tag_prefix);
    let tags = ctx
        .prev_version
        .map(|prev| (tag(prev), tag(&ctx.new_version)));
    let release = build_version_release(
        ctx.raw_commits,
        &ctx.new_version,
        tags.as_ref().map(|(from, to)| (from.as_str(), to.as_str())),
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
