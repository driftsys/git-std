//! Protect files outside the staged set in fix mode (#624).
//!
//! The hook's stash holds the content of the work tree before the commands
//! ran: tracked files in the stash commit, untracked files in its third
//! parent. After the commands, the hook compares the work tree with that
//! content through Git, so Git compares symbolic links, file modes, and
//! content, and reads file names as raw bytes. Staged paths are left out,
//! because the commands are expected to change them. Paths staged as deleted
//! are left out of the tracked comparison: on a case-insensitive file system
//! the stash records the source of a case-only rename as present, because the
//! file system matches the target file to that name. A file at a path staged
//! as deleted, such as a file kept by `git rm --cached`, is untracked, so it
//! is compared with the third parent, from which the stash apply restored it
//! before the commands ran (see [`super::staged_deletion`], #632).
//!
//! When a changed file had an unstaged edit or was untracked, the stash holds
//! the only copy of its original content. The hook then saves the stash
//! commit as [`BACKUP_REF`] before it drops the stash, so that a formatter
//! that rewrites the whole work tree does not add an entry to the stash list
//! on every commit. The reflog of that ref keeps the earlier backups until
//! Git expires them. Otherwise the stash is dropped, because HEAD still holds
//! the original content.
//!
//! A command can also stage a file that the user did not stage, for example
//! with `git add`. The hook finds such files by comparing the index with the
//! index that the stash recorded, and reports them as staged by a command.

use std::collections::HashSet;
use std::process::Command;

use crate::app::OutputFormat;
use crate::ui;

use super::failure;

/// The ref that holds the latest fix-mode backup. Its reflog lists the
/// earlier backups.
const BACKUP_REF: &str = "refs/git-std/backup";

/// The files outside the staged set that the commands changed or staged.
struct Inspection {
    /// Changed paths, in the order Git lists them.
    changed: Vec<Vec<u8>>,
    /// Paths that a command staged and the user did not, in the order Git
    /// lists them.
    staged_by_command: Vec<Vec<u8>>,
    /// Whether the stash holds the only copy of a changed path.
    is_only_in_stash: bool,
}

/// Report the files outside the staged set that the commands changed or
/// staged. When the stash holds the only copy of the original content of one
/// of them, save the stash commit as [`BACKUP_REF`]. Then drop the stash.
///
/// Returns the backup commit when one is saved. When the inspection or the
/// backup fails, the stash stays in the stash list and the error names it.
/// When the stash cannot be dropped after the backup is saved, the error also
/// names the backup and the command that restores a file from it.
pub(super) fn settle(
    format: OutputFormat,
    stash_sha: &str,
    staged_files: &[String],
    staged_deletions: &[String],
) -> Result<Option<String>, i32> {
    let inspection = inspect(stash_sha, staged_files, staged_deletions)
        .map_err(|message| failure::emit(format, kept_stash(&message, stash_sha)))?;
    if format != OutputFormat::Json {
        report(&inspection);
    }
    if !inspection.is_only_in_stash {
        failure::drop_stash(format, stash_sha)?;
        return Ok(None);
    }
    save_backup(stash_sha)
        .map_err(|message| failure::emit(format, kept_stash(&message, stash_sha)))?;
    super::stash::stash_drop(stash_sha).map_err(|message| {
        failure::emit(
            format,
            format!(
                "{message}; the original content is saved in {BACKUP_REF} ({stash_sha}) — \
                 restore a file with `git restore --source={stash_sha} -- <file>`, or \
                 `--source={stash_sha}^3` for an untracked file"
            ),
        )
    })?;
    if format != OutputFormat::Json {
        ui::hint(&format!(
            "the original content is saved in {BACKUP_REF} ({stash_sha}) — restore a file with \
             `git restore --source={stash_sha} -- <file>`, or `--source={stash_sha}^3` for an \
             untracked file; `git reflog {BACKUP_REF}` lists earlier backups"
        ));
    }
    Ok(Some(stash_sha.to_string()))
}

/// The error message for a failure that keeps the stash in the stash list,
/// with the commands that show its content. `git stash show` does not show
/// untracked files, and its `--include-untracked` option needs Git 2.32, so
/// the message names the commit that holds them, when the stash has one.
/// Recent Git versions create that commit even without untracked files. When
/// Git cannot tell, the message names it anyway.
fn kept_stash(message: &str, stash_sha: &str) -> String {
    let untracked = format!("{stash_sha}^3");
    let mut text = format!(
        "{message}; the fix-mode stash ({stash_sha}) is kept — inspect it with \
         `git stash show -p {stash_sha}`"
    );
    if has_revision(&untracked).unwrap_or(true) {
        text.push_str(&format!(
            "; untracked files are in `{untracked}` (`git show {untracked}`)"
        ));
    }
    text
}

/// Warn about each file that a command changed or staged outside the staged
/// set. A file that a command staged is reported as staged, whether or not
/// the command also changed it.
fn report(inspection: &Inspection) {
    let staged_by_command: HashSet<&[u8]> = inspection
        .staged_by_command
        .iter()
        .map(Vec::as_slice)
        .collect();
    for path in &inspection.changed {
        if !staged_by_command.contains(path.as_slice()) {
            ui::warning(&format!(
                "{}: changed by a hook command but not staged",
                String::from_utf8_lossy(path)
            ));
        }
    }
    for path in &inspection.staged_by_command {
        ui::warning(&format!(
            "{}: staged by a hook command",
            String::from_utf8_lossy(path)
        ));
    }
}

/// Point [`BACKUP_REF`] at the stash commit, and record the change in the
/// reflog of the ref, which Git does not create for this ref by default.
fn save_backup(stash_sha: &str) -> Result<(), String> {
    let status = Command::new("git")
        .args([
            "update-ref",
            "--create-reflog",
            "-m",
            "git-std: fix-mode backup",
            BACKUP_REF,
            stash_sha,
        ])
        .status()
        .map_err(|error| format!("failed to save the fix-mode backup: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!(
            "failed to save the fix-mode backup in {BACKUP_REF}"
        ))
    }
}

fn inspect(
    stash_sha: &str,
    staged_files: &[String],
    staged_deletions: &[String],
) -> Result<Inspection, String> {
    let staged: HashSet<&[u8]> = staged_files.iter().map(|path| path.as_bytes()).collect();
    let staged_or_deleted: HashSet<&[u8]> = staged
        .iter()
        .copied()
        .chain(staged_deletions.iter().map(|path| path.as_bytes()))
        .collect();

    // Tracked files: the stash commit against the work tree. This uses the
    // real index, so unchanged files are skipped by their cached stat data.
    let tracked = outside(
        git_paths(
            &[
                "diff",
                "--name-only",
                "-z",
                "--no-renames",
                "--ignore-submodules",
                stash_sha,
            ],
            None,
        )?,
        &staged_or_deleted,
    );
    let edited: HashSet<Vec<u8>> = git_paths(
        &[
            "diff",
            "--name-only",
            "-z",
            "--no-renames",
            "--ignore-submodules",
            &format!("{stash_sha}^2"),
            stash_sha,
        ],
        None,
    )?
    .into_iter()
    .collect();
    let mut is_only_in_stash = tracked.iter().any(|path| edited.contains(path));
    let mut changed = tracked;

    // Files that a command staged: the index against the index that the stash
    // recorded. Submodules are compared too, whatever the user's
    // `diff.ignoreSubmodules` setting: a submodule pointer that a command
    // staged goes into the commit like any other staged change.
    let staged_by_command = outside(
        git_paths(
            &[
                "diff",
                "--cached",
                "--name-only",
                "-z",
                "--no-renames",
                "--ignore-submodules=none",
                &format!("{stash_sha}^2"),
            ],
            None,
        )?,
        &staged_or_deleted,
    );

    // Untracked files: the third parent, read into a temporary index, so the
    // real index is not changed.
    let untracked_tree = format!("{stash_sha}^3");
    if has_revision(&untracked_tree)? {
        let dir = tempfile::tempdir()
            .map_err(|error| format!("failed to create a temporary index: {error}"))?;
        let index = dir.path().join("index");
        let index = index.to_str().ok_or("temporary index path is not UTF-8")?;
        git_paths(&["read-tree", &untracked_tree], Some(index))?;
        let untracked = outside(
            git_paths(&["diff", "--name-only", "-z", "--no-renames"], Some(index))?,
            &staged,
        );
        is_only_in_stash |= !untracked.is_empty();
        changed.extend(untracked);
    }

    Ok(Inspection {
        changed,
        staged_by_command,
        is_only_in_stash,
    })
}

/// Keep the paths that are not staged.
fn outside(paths: Vec<Vec<u8>>, staged: &HashSet<&[u8]>) -> Vec<Vec<u8>> {
    paths
        .into_iter()
        .filter(|path| !staged.contains(path.as_slice()))
        .collect()
}

pub(super) fn has_revision(revision: &str) -> Result<bool, String> {
    let status = Command::new("git")
        .args(["rev-parse", "--verify", "--quiet", revision])
        .stdout(std::process::Stdio::null())
        .status()
        .map_err(|error| format!("failed to inspect the fix-mode stash: {error}"))?;
    match status.code() {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => Err("failed to inspect the fix-mode stash".to_string()),
    }
}

/// Run Git with `-z` output, optionally on another index file, and return the
/// raw paths.
///
/// Two settings of the user would break the comparison, so they are pinned:
/// `diff.autoRefreshIndex=true` makes `git diff` skip files whose only change
/// is the modification time, and `diff.relative=false` makes it list every
/// path from the top of the work tree, not only the files below the current
/// directory. The setting is used instead of `--no-relative`, which old Git
/// versions do not have.
fn git_paths(args: &[&str], index: Option<&str>) -> Result<Vec<Vec<u8>>, String> {
    let mut command = Command::new("git");
    command
        .args([
            "-c",
            "diff.autoRefreshIndex=true",
            "-c",
            "diff.relative=false",
        ])
        .args(args);
    if let Some(index) = index {
        command.env("GIT_INDEX_FILE", index);
    }
    let output = command
        .output()
        .map_err(|error| format!("failed to compare files with the fix-mode stash: {error}"))?;
    if !output.status.success() {
        return Err("failed to compare files with the fix-mode stash".to_string());
    }
    Ok(split_paths(&output.stdout))
}

fn split_paths(output: &[u8]) -> Vec<Vec<u8>> {
    output
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
        .map(<[u8]>::to_vec)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_paths_keeps_raw_bytes() {
        assert_eq!(
            split_paths(b"a.txt\0caf\xe9.bin\0"),
            vec![b"a.txt".to_vec(), b"caf\xe9.bin".to_vec()]
        );
    }

    #[test]
    fn outside_drops_staged_paths_only() {
        let staged: HashSet<&[u8]> = [b"staged.txt".as_slice()].into_iter().collect();
        assert_eq!(
            outside(vec![b"staged.txt".to_vec(), b"other.txt".to_vec()], &staged),
            vec![b"other.txt".to_vec()]
        );
    }
}
