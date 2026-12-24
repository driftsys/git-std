//! The push of a release with `--push`.

use std::path::Path;

use crate::app::OutputFormat;
use crate::git;
use crate::ui;

use super::BumpOptions;
use super::error::machine_or_human_error;

/// The remote that a bump with these options pushes to.
///
/// `None` with `--no-commit` or `--no-tag`: `--follow-tags` degenerates to a
/// plain branch push when there is no tag.
pub(super) fn push_target(opts: &BumpOptions) -> Option<&str> {
    if opts.no_commit || opts.no_tag {
        None
    } else {
        opts.push.as_deref()
    }
}

/// In a dry run, state what `--push` would do.
pub(super) fn print_planned_push(opts: &BumpOptions) {
    if let Some(remote) = push_target(opts) {
        ui::info(&format!("Would push to {remote}"));
    } else if let Some(remote) = &opts.push {
        ui::warning(&format!(
            "Would skip push to {remote}: incompatible with --no-commit or --no-tag"
        ));
    }
}

/// Push the release commit and its tags to the [`push_target`]. If `--push` is
/// given but has no target, only print a warning.
///
/// Returns the exit code of a reported error.
pub(super) fn push_release(dir: &Path, opts: &BumpOptions) -> Result<(), i32> {
    let Some(remote) = push_target(opts) else {
        if opts.push.is_some() {
            ui::warning("--push skipped: incompatible with --no-commit or --no-tag");
        }
        return Ok(());
    };
    git::push_follow_tags(dir, remote).map_err(|e| {
        machine_or_human_error(
            opts,
            "GITSTD-GIT-OPERATION",
            format!("cannot push to {remote}: {e}"),
            2,
        )
    })?;
    if opts.format != OutputFormat::Json {
        ui::info(&format!("Pushed to {remote}"));
    }
    Ok(())
}
