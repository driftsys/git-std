//! Keep unstaged edits of staged files out of the commit in fix mode (#607).
//!
//! A file can have staged content and further unstaged edits. The formatters
//! of fix mode must see the staged content only, and the edits must come back
//! as unstaged edits afterwards. The hook therefore:
//!
//! 1. saves the edits as a binary patch (index to work tree) and records the
//!    index as a tree, before it changes anything ([`save`]);
//! 2. reverses the patch on the work tree, so the work tree holds the staged
//!    content ([`reset_work_tree`]). `git apply --reverse` writes the target
//!    of a staged symbolic link as a regular file, so a path whose unstaged
//!    edit changes its type is written from the recorded index instead
//!    (#646);
//! 3. applies the patch to the work tree only, after the formatters ran and
//!    their output is staged ([`put_back`]).
//!
//! When step 3 does not apply cleanly, the formatter changed the lines that
//! the edits touch. The hook then restores the original index and the
//! content of the staged files ([`restore`]) and stops. The hook's stash is
//! kept, because commands can also change files that are not staged, and only
//! the stash holds their original content.
//!
//! The patch and the tree id live in a recovery directory inside the Git
//! directory of the current worktree. The directory is removed when the hook
//! succeeds and kept on every failure.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::app::OutputFormat;
use crate::ui;

use super::failure;
use super::output::print_failure_hints;
use super::stash::literal_git;

/// The unstaged edits of the staged files, saved before the hook changes
/// anything.
pub(super) struct Saved {
    /// Recovery directory that holds the patch.
    dir: PathBuf,
    /// Binary patch from the index to the work tree.
    patch: PathBuf,
    /// The index before the hook, as a tree.
    index_tree: String,
    /// The staged paths whose work tree content the hook may change.
    paths: Vec<String>,
    /// The staged paths whose unstaged edit changes the type of the entry,
    /// for example a staged symbolic link that is a regular file on disk.
    type_changed: Vec<String>,
    /// The top of the work tree. The paths and the patch are relative to it,
    /// so the commands that use them run there (#638).
    root: PathBuf,
}

/// Resolve a file name inside the git directory. `--git-path` gives the
/// directory of the current work tree, so this also works in a linked worktree.
/// Old Git versions print a path relative to the working directory, so the
/// result is joined to it; an absolute result stays as it is.
fn git_path(name: &str) -> Result<PathBuf, String> {
    let output = Command::new("git")
        .args(["rev-parse", "--git-path", name])
        .output()
        .map_err(|error| format!("failed to locate the git directory: {error}"))?;
    if !output.status.success() {
        return Err("failed to locate the git directory".to_string());
    }
    let path = PathBuf::from(String::from_utf8_lossy(&output.stdout).trim_end_matches('\n'));
    let current = std::env::current_dir()
        .map_err(|error| format!("failed to read the working directory: {error}"))?;
    Ok(current.join(path))
}

/// Create a new directory named `<prefix>-<n>` in `parent`, with the first
/// `n` from 1 that is free. `create_dir` fails when the name exists, so the
/// recovery files of an earlier interrupted run are never reused.
fn create_unique_dir(parent: &Path, prefix: &str) -> Result<PathBuf, String> {
    for counter in 1.. {
        let dir = parent.join(format!("{prefix}-{counter}"));
        match std::fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(format!("failed to create {}: {error}", dir.display())),
        }
    }
    unreachable!("the counter does not end")
}

/// Run Git with literal paths and return its standard output.
fn output_of(mut command: Command, failure: &str) -> Result<Vec<u8>, String> {
    let output = command
        .output()
        .map_err(|error| format!("{failure}: {error}"))?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(failure.to_string())
    }
}

/// Save the unstaged edits of `staged` as a patch, or return `None` when no
/// staged file has an unstaged edit.
///
/// The diff options keep the patch independent of the user's configuration:
/// `diff.external`, `diff.*.textconv`, `diff.context`, `diff.noprefix`,
/// `diff.mnemonicPrefix`, `diff.relative`, `diff.renames` and `color.*` would
/// each change the patch or make it unusable. `core.quotePath` needs no
/// option, because `git apply` reads both quoted and unquoted names. Renames
/// are off because the paths are staged names: a rename target is a file of
/// the index, and its source is not in the work tree.
///
/// `staged` are relative to `root`, the top of the work tree.
///
/// Fails before the hook changes anything when the index has an
/// intent-to-add entry, because `git write-tree` leaves such entries out and
/// the restore could not bring them back.
pub(super) fn save(root: &Path, staged: &[String]) -> Result<Option<Saved>, String> {
    if staged.is_empty() {
        return Ok(None);
    }
    let mut diff = literal_git();
    diff.current_dir(root);
    // `diff.relative` is a configuration key, because old Git versions have no
    // `--no-relative` option and ignore a key they do not know.
    diff.args([
        "-c",
        "diff.relative=false",
        "diff",
        "--binary",
        "--no-renames",
        "--no-ext-diff",
        "--no-textconv",
        "--no-color",
        "--unified=3",
        "--src-prefix=a/",
        "--dst-prefix=b/",
        "--",
    ]);
    diff.args(staged);
    let patch = output_of(diff, "failed to save unstaged edits of staged files")?;
    if patch.is_empty() {
        return Ok(None);
    }
    let mut added = literal_git();
    added.args(["diff", "--name-only", "--diff-filter=A", "-z"]);
    let added = output_of(added, "failed to inspect intent-to-add entries")?;
    if !added.is_empty() {
        let names: Vec<String> = added
            .split(|byte| *byte == 0)
            .filter(|name| !name.is_empty())
            .map(|name| String::from_utf8_lossy(name).into_owned())
            .collect();
        return Err(format!(
            "fix mode (~) does not support intent-to-add entries (git add -N): {}",
            names.join(", ")
        ));
    }
    let mut type_changed = literal_git();
    type_changed.current_dir(root).args([
        "-c",
        "diff.relative=false",
        "diff",
        "--name-only",
        "-z",
        "--no-renames",
        "--diff-filter=T",
        "--",
    ]);
    type_changed.args(staged);
    let type_changed: Vec<String> = output_of(type_changed, "failed to inspect type changes")?
        .split(|byte| *byte == 0)
        .filter(|name| !name.is_empty())
        .map(|name| String::from_utf8_lossy(name).into_owned())
        .collect();
    let mut write_tree = Command::new("git");
    write_tree.arg("write-tree");
    let index_tree = String::from_utf8_lossy(&output_of(
        write_tree,
        "failed to record the index before fix mode",
    )?)
    .trim()
    .to_string();
    let parent = git_path("git-std-hook")?
        .parent()
        .map(Path::to_path_buf)
        .ok_or("failed to locate the git directory")?;
    let dir = create_unique_dir(&parent, &format!("git-std-hook-{}", std::process::id()))?;
    let saved = Saved {
        patch: dir.join("unstaged.patch"),
        dir,
        index_tree,
        paths: staged.to_vec(),
        type_changed,
        root: root.to_path_buf(),
    };
    std::fs::write(&saved.patch, &patch)
        .and_then(|()| std::fs::write(saved.dir.join("index-tree"), &saved.index_tree))
        .map_err(|error| {
            let _ = std::fs::remove_dir_all(&saved.dir);
            format!("failed to save unstaged edits: {error}")
        })?;
    Ok(Some(saved))
}

impl Saved {
    fn apply(&self, reverse: bool) -> Result<(), String> {
        let mut command = Command::new("git");
        command
            .current_dir(&self.root)
            .args(["apply", "--whitespace=nowarn"]);
        if reverse {
            command.arg("--reverse");
        }
        let output = command
            .arg(&self.patch)
            .output()
            .map_err(|error| format!("failed to run git apply: {error}"))?;
        if output.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&output.stderr)
                .trim()
                .replace('\n', "; "))
        }
    }
}

/// Turn the work tree content of the saved paths back into the staged
/// content, by reversing the patch. A path whose unstaged edit changes the
/// type of the entry is then written from the recorded index tree, because
/// `git apply --reverse` writes the target of a staged symbolic link as a
/// regular file (#646).
pub(super) fn reset_work_tree(saved: &Saved) -> Result<(), String> {
    saved
        .apply(true)
        .map_err(|reason| format!("failed to isolate staged content: {reason}"))?;
    if saved.type_changed.is_empty() {
        return Ok(());
    }
    // After the stash apply, the index holds the content of HEAD for a path
    // that HEAD has, so the staged entries are read from the recorded index
    // tree. The index is not changed.
    let mut restore = literal_git();
    restore.current_dir(&saved.root).args([
        "restore",
        &format!("--source={}", saved.index_tree),
        "--worktree",
        "--",
    ]);
    restore.args(&saved.type_changed);
    let output = restore
        .output()
        .map_err(|error| format!("failed to isolate staged content of type changes: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "failed to isolate staged content of type changes: {}",
            String::from_utf8_lossy(&output.stderr)
                .trim()
                .replace('\n', "; ")
        ))
    }
}

/// Restore the index and the work tree of the staged paths to the state
/// before the hook: the index from its tree, the work tree from the index,
/// then the saved edits on top. `git read-tree` takes the index lock and
/// replaces the index atomically.
fn restore(saved: &Saved) -> Result<(), String> {
    match Command::new("git")
        .args(["read-tree", &saved.index_tree])
        .status()
    {
        Ok(status) if status.success() => {}
        _ => return Err("failed to restore the index".to_string()),
    }
    let mut checkout = literal_git();
    checkout
        .current_dir(&saved.root)
        .args(["checkout-index", "--force", "--"]);
    checkout.args(&saved.paths);
    match checkout.status() {
        Ok(status) if status.success() => {}
        _ => return Err("failed to restore staged files".to_string()),
    }
    saved.apply(false)
}

/// Sentence that points to the stash, which holds the original content of
/// every file that a command may have changed.
fn stash_notice(stash_sha: Option<&str>) -> String {
    match stash_sha {
        Some(sha) => format!(
            "; files outside the staged set are not restored, their original content is in the \
             stash {sha} — inspect it with `git stash show -p {sha}`, \
             then drop it from `git stash list` once recovered"
        ),
        None => String::new(),
    }
}

/// Append the outcome of [`restore`] to a failure message. Used when a later
/// step of fix mode failed and the saved edits are not back in place. The
/// message names the recovery directory, and the stash when there is one.
pub(super) fn with_restore(
    saved: Option<&Saved>,
    message: String,
    stash_sha: Option<&str>,
) -> String {
    let Some(saved) = saved else {
        return message;
    };
    let recovery = saved.dir.display();
    let notice = stash_notice(stash_sha);
    match restore(saved) {
        Ok(()) => format!(
            "{message}; restored the staged files and their unstaged edits; recovery files: \
             {recovery}{notice}"
        ),
        Err(error) => format!(
            "{message}; failed to restore the original changes ({error}); your unstaged edits \
             are saved in {recovery}{notice}"
        ),
    }
}

/// Stop the hook after a failure in fix mode and return the exit code.
///
/// Keep the hook's stash and name it in the message, with or without saved
/// edits. The stash can hold the only copy of an untracked file or of an
/// unstaged edit that a command changed, and the hook cannot tell whether a
/// command changed one when it stops here. With saved edits, also restore the
/// original state.
pub(super) fn abort(
    saved: Option<&Saved>,
    format: OutputFormat,
    hook: &str,
    stash_sha: Option<&str>,
    message: String,
) -> i32 {
    let message = match saved {
        Some(_) => with_restore(saved, message, stash_sha),
        None => format!("{message}{}", stash_notice(stash_sha)),
    };
    let code = failure::emit(format, message);
    if format != OutputFormat::Json {
        if saved.is_some() {
            ui::hint(
                "to commit anyway, stage the file as it is, or run the commit with \
                 GIT_STD_SKIP_HOOKS=1",
            );
        }
        print_failure_hints(hook);
    }
    code
}

/// Apply the saved edits to the work tree, after the formatters ran, and
/// remove the recovery directory.
///
/// When the patch does not apply, restore the original state, keep the stash
/// and return the exit code of the failure.
pub(super) fn put_back(
    saved: Option<&Saved>,
    format: OutputFormat,
    hook: &str,
    stash_sha: Option<&str>,
) -> Result<(), i32> {
    let Some(saved) = saved else {
        return Ok(());
    };
    match saved.apply(false) {
        Ok(()) => {
            let _ = std::fs::remove_dir_all(&saved.dir);
            Ok(())
        }
        Err(reason) => Err(abort(
            Some(saved),
            format,
            hook,
            stash_sha,
            format!(
                "fix mode (~) cannot keep your unstaged edits: the formatters changed the lines \
                 they touch ({reason})"
            ),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::create_unique_dir;

    #[test]
    fn create_unique_dir_skips_names_that_exist() {
        let parent = tempfile::tempdir().unwrap();
        let first = create_unique_dir(parent.path(), "recovery").unwrap();
        std::fs::write(first.join("kept"), "earlier run").unwrap();
        let second = create_unique_dir(parent.path(), "recovery").unwrap();
        assert_ne!(first, second);
        assert!(second.ends_with("recovery-2"));
        assert_eq!(
            std::fs::read_to_string(first.join("kept")).unwrap(),
            "earlier run"
        );
    }
}
