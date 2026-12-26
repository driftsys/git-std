//! The push of a release with `--push`.

use std::path::Path;

use crate::app::OutputFormat;
use crate::git;
use crate::git::cmd::{git, git_success};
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

/// After a bump without `--push` that created a release tag, the command that
/// pushes the current branch and `tags`.
pub(super) fn release_push_command(
    dir: &Path,
    opts: &BumpOptions,
    tags: &[&str],
) -> Option<String> {
    needs_push_command(opts).then(|| {
        let branch = branch_name(dir);
        let remote = git::push_remote(dir, branch.as_deref());
        push_command(&remote, branch.as_deref(), tags)
    })
}

/// The current branch, or `None` for a detached HEAD.
fn branch_name(dir: &Path) -> Option<String> {
    git::current_branch(dir)
        .ok()
        .filter(|name| name.as_str() != "HEAD")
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
        Some(branch) => command.push_str(&same_name(&format!("refs/heads/{branch}"))),
        None => command.push_str("HEAD:refs/heads/<branch>"),
    }
    for tag in tags {
        command.push(' ');
        command.push_str(&same_name(&format!("refs/tags/{tag}")));
    }
    command
}

/// The refspec that pushes `name` to the ref of the same name, as one word of a
/// shell command. Without a destination, `remote.<name>.push` and
/// `push.default=upstream` can choose another one, or force the push.
fn same_name(name: &str) -> String {
    shell_word(&format!("{name}:{name}"))
}

/// Whether `branch` on `remote` has a commit that `head` does not have. `false`
/// if the remote cannot be queried.
fn has_other_commits(dir: &Path, remote: &str, branch: &str, head: &str) -> bool {
    // The push URLs can be other than the URL that `git ls-remote` reads.
    let urls = git(dir, &["remote", "get-url", "--push", "--all", remote])
        .unwrap_or_else(|_| remote.to_string());
    let name = format!("refs/heads/{branch}");
    urls.lines().any(|url| {
        let refs = git(dir, &["ls-remote", url, &name]).unwrap_or_default();
        refs.lines()
            .filter_map(|line| line.split_once('\t'))
            // Git cannot answer for a commit that is not in this repository.
            .any(|(oid, found)| {
                let is_ancestor = ["merge-base", "--is-ancestor", oid, head];
                found == name && !git_success(dir, &is_ancestor).unwrap_or(false)
            })
    })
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
/// After a failed push, the text output names the command that pushes the
/// release. If the remote already has a release tag, or its branch has other
/// commits, the command would fail too: there is no command then.
///
/// Returns the exit code of a reported error.
pub(super) fn push_release(dir: &Path, opts: &BumpOptions, tags: &[&str]) -> Result<(), i32> {
    let Some(remote) = push_target(opts) else {
        if opts.push.is_some() {
            ui::warning("--push skipped: incompatible with --no-commit or --no-tag");
        }
        return Ok(());
    };
    // A `pre-push` hook can switch the branch during the push.
    let branch = branch_name(dir);
    let head = git::head_oid(dir);
    let taken = git::first_tag_on_remote(dir, remote, tags);
    let is_taken = matches!(taken, Ok(Some(_)));
    let pushed = match taken {
        Ok(Some(tag)) => Err(format!("the remote already has the tag {tag}")),
        Ok(None) => git::push_follow_tags(dir, remote).map_err(|e| e.to_string()),
        Err(e) => Err(e.to_string()),
    };
    pushed.map_err(|e| {
        let code = machine_or_human_error(
            opts,
            "GITSTD-GIT-OPERATION",
            format!("cannot push to {remote}: {e}"),
            2,
        );
        if opts.format != OutputFormat::Json && !is_taken {
            match (&branch, &head) {
                (Some(branch), Ok(head)) if has_other_commits(dir, remote, branch, head) => {
                    ui::hint(&format!(
                        "{remote}/{branch} has other commits: a rebase leaves the release tag \
                         on the old commit, so make the release again on top of them"
                    ));
                }
                _ => {
                    let command = push_command(remote, branch.as_deref(), tags);
                    ui::hint(&format!("to push the release: {command}"));
                }
            }
        }
        code
    })?;
    if opts.format != OutputFormat::Json {
        ui::info(&format!("Pushed to {remote}"));
    }
    Ok(())
}
