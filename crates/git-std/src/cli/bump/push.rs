//! The push of a release with `--push`.

use std::path::Path;

use crate::app::OutputFormat;
use crate::git;
use crate::ui;

use super::BumpOptions;
use super::error::{git_failure, machine_or_human_error};

/// The remote that a bump with these options pushes to.
///
/// `None` with `--no-commit` or `--no-tag`, because there is no release tag to
/// push.
pub(super) fn push_target(opts: &BumpOptions) -> Option<&str> {
    if opts.no_commit || opts.no_tag {
        None
    } else {
        opts.push.as_deref()
    }
}

/// Stop a bump with `--push` if Git is set to push only the submodules: `git push`
/// then reports success, but does not push the release.
pub(super) fn refuse_submodule_only_push(dir: &Path, opts: &BumpOptions) -> Result<(), i32> {
    let Some(remote) = push_target(opts) else {
        return Ok(());
    };
    match git::config_value(dir, "push.recurseSubmodules") {
        Ok(value) if value.eq_ignore_ascii_case("only") => Err(git_failure(
            opts,
            format!("cannot push to {remote}: push.recurseSubmodules=only pushes only submodules"),
        )),
        _ => Ok(()),
    }
}

/// After a bump without `--push` that created a release tag, print the command
/// that pushes the release.
pub(super) fn print_push_command(dir: &Path, opts: &BumpOptions, tags: &[&str]) {
    if needs_push_command(opts) {
        let branch = git::current_branch(dir)
            .ok()
            .filter(|name| name.as_str() != "HEAD");
        let remote = git::push_remote(dir, branch.as_deref());
        let command = push_command(&remote, branch.as_deref(), tags);
        ui::info(&format!("Push with: {command}"));
    }
}

/// Whether the bump creates a release tag and does not push it.
pub(super) fn needs_push_command(opts: &BumpOptions) -> bool {
    opts.push.is_none() && !opts.no_commit && !opts.no_tag
}

/// The command that pushes `branch` and `tags` to `remote`, all of them or none.
/// It fails if the remote has one of the tags on another object, or if a commit
/// of a submodule is on no remote.
pub(super) fn push_command(remote: &str, branch: Option<&str>, tags: &[&str]) -> String {
    let mut command =
        String::from("git push --atomic --no-follow-tags --recurse-submodules=check ");
    command.push_str(&shell_word(remote));
    command.push(' ');
    match branch {
        Some(branch) => command.push_str(&shell_word(&format!("refs/heads/{branch}"))),
        None => command.push_str("HEAD:refs/heads/<branch>"),
    }
    for tag in tags {
        command.push(' ');
        command.push_str(&shell_word(&format!("refs/tags/{tag}")));
    }
    command
}

/// `text` as one word of a shell command.
fn shell_word(text: &str) -> String {
    let is_plain = |c: char| c.is_ascii_alphanumeric() || "._/@+=:-".contains(c);
    if text.chars().all(is_plain) {
        text.to_string()
    } else {
        format!("'{}'", text.replace('\'', "'\\''"))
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

/// Push the release commit and its `tags` to the [`push_target`]. If `--push` is
/// given but has no target, only print a warning.
///
/// Returns the exit code of a reported error.
pub(super) fn push_release(dir: &Path, opts: &BumpOptions, tags: &[&str]) -> Result<(), i32> {
    let Some(remote) = push_target(opts) else {
        if opts.push.is_some() {
            ui::warning("--push skipped: incompatible with --no-commit or --no-tag");
        }
        return Ok(());
    };
    let pushed = match git::first_tag_on_remote(dir, remote, tags) {
        Ok(Some(tag)) => Err(format!("the remote already has the tag {tag}")),
        Ok(None) => git::push_follow_tags(dir, remote).map_err(|e| e.to_string()),
        Err(e) => Err(e.to_string()),
    };
    pushed.map_err(|e| {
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
