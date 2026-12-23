use std::ffi::OsString;
use std::path::Path;
use std::process::Command;

use crate::ui;

/// Fetch all tracked files for glob filtering in non-pre-commit hooks.
///
/// Returns raw file paths from `git ls-files -z`. Only called when at least one
/// command has a glob pattern and the hook is not `pre-commit` (pre-commit
/// reuses the already-fetched staged files instead).
pub(super) fn fetch_tracked_files() -> Result<Vec<String>, String> {
    git_paths(&["ls-files", "-z"], "failed to inspect tracked files")
}

/// Fetch staged file paths matching the given `--diff-filter`.
///
/// Returns raw file paths from
/// `git diff --cached --name-only -z --diff-filter=<filter>` relative to the
/// working tree root, or an error when Git cannot inspect the index. The `-z`
/// option stops Git from quoting names with non-ASCII characters (#606).
///
/// On Unix each name keeps the bytes that Git reports, so a hook command gets
/// a name that is not valid UTF-8 unchanged (#677).
pub(super) fn fetch_staged(filter: &str) -> Result<Vec<OsString>, String> {
    let output = git_output(
        &[
            "diff",
            "--cached",
            "--name-only",
            "-z",
            &format!("--diff-filter={filter}"),
        ],
        "failed to inspect staged files",
    )?;
    Ok(output
        .split(|byte| *byte == 0)
        .filter(|name| !name.is_empty())
        .map(raw_name)
        .collect())
}

#[cfg(unix)]
fn raw_name(name: &[u8]) -> OsString {
    std::os::unix::ffi::OsStringExt::from_vec(name.to_vec())
}

/// Git for Windows reports names as UTF-8.
#[cfg(not(unix))]
fn raw_name(name: &[u8]) -> OsString {
    String::from_utf8_lossy(name).into_owned().into()
}

/// Convert staged names to text, for glob matching and for fix mode.
///
/// A name that is not valid UTF-8 gets replacement characters. Fix mode never
/// uses such a name, because [`ensure_utf8_staged_paths`] stops it first.
pub(super) fn lossy_names(names: &[OsString]) -> Vec<String> {
    names
        .iter()
        .map(|name| name.to_string_lossy().into_owned())
        .collect()
}

/// Re-apply staged deletions after the stash dance.
///
/// Runs `git update-index --force-remove -- <files>` to restore the deletion
/// state in the index without touching the working tree. This undoes the
/// effect of `stash apply` which restores deleted files. The hook also calls
/// it directly after the stash apply, for the paths that
/// [`super::staged_deletion::prepare_stash_apply`] staged (#632).
///
/// `update-index --force-remove` is used instead of `git rm --cached`
/// because it operates on exact index paths rather than resolving each path
/// against the working tree. `git rm --cached` refuses a path that used to
/// be a file but is now a directory on disk (e.g. a deleted file replaced
/// by a same-named directory in the same change) unless given `-r` — and
/// `-r` would also recursively strip any unrelated staged additions nested
/// under that directory (#533). `update-index --force-remove` has neither
/// problem: it is a no-op when the path is already gone from the index.
///
/// `files` are relative to `root`, the top of the work tree, where the
/// command runs, so the hook can run in a subdirectory (#638).
///
/// Returns an error if the command fails. A failure means the user's `git rm`
/// intent would be silently lost — callers must treat this as fatal.
pub(super) fn restage_deletions(root: &Path, files: &[String]) -> Result<(), String> {
    if files.is_empty() {
        return Ok(());
    }
    // The paths go on standard input: a large directory removed with
    // `git rm -r --cached` has more paths than a command line can hold (#641).
    let mut cmd = literal_git();
    cmd.args(["update-index", "--force-remove", "-z", "--stdin"]);
    match super::path_input::run_with_paths(cmd, root, files) {
        Ok(s) if s.success() => Ok(()),
        Ok(s) => {
            let code = s.code().unwrap_or(-1);
            Err(format!(
                "git update-index --force-remove failed (exit {code}) — staged deletions may be lost"
            ))
        }
        Err(e) => Err(format!(
            "git update-index --force-remove failed after fix-mode stash dance: {e}"
        )),
    }
}

/// Check whether any staged entries are submodules (mode `160000`).
///
/// Parses `git diff --cached --diff-filter=ACMRT --raw -z` and looks for the
/// submodule file mode in the new mode field of each record. Reading only
/// that field keeps a path that contains the text `160000` from matching.
/// The `T` status includes a file replaced by a submodule entry (#633).
/// Returns `true` if at least one submodule entry is staged.
pub(super) fn has_staged_submodules() -> Result<bool, String> {
    let output = git_output(
        &["diff", "--cached", "--diff-filter=ACMRT", "--raw", "-z"],
        "failed to inspect staged submodules",
    )?;
    let mut fields = output
        .split(|byte| *byte == 0)
        .filter(|field| !field.is_empty());
    while let Some(record) = fields.next() {
        // A record is `:<old mode> <new mode> <old id> <new id> <status>`,
        // followed by one path, or two paths for a rename or a copy.
        let record = String::from_utf8_lossy(record);
        let mut parts = record.trim_start_matches(':').split(' ');
        let new_mode = parts.nth(1);
        let status = parts.nth(2).unwrap_or("");
        if new_mode == Some("160000") {
            return Ok(true);
        }
        let path_count = if status.starts_with('R') || status.starts_with('C') {
            2
        } else {
            1
        };
        for _ in 0..path_count {
            fields.next();
        }
    }
    Ok(false)
}

/// Read the commit SHA at the top of the shared stash stack, or `None`
/// when the stack is empty.
///
/// Git worktrees share a single `refs/stash`, so the top may be a stash
/// created by another worktree. Callers use this to identify the exact
/// stash this hook created rather than trusting the positional
/// `stash@{0}`.
fn stash_top() -> Result<Option<String>, String> {
    let output = Command::new("git")
        .args(["rev-parse", "--verify", "--quiet", "refs/stash"])
        .output()
        .map_err(|error| format!("failed to inspect fix-mode stash: {error}"))?;
    if !output.status.success() {
        return if output.status.code() == Some(1) {
            Ok(None)
        } else {
            Err("failed to inspect fix-mode stash".to_string())
        };
    }
    let sha = String::from_utf8_lossy(&output.stdout).trim().to_string();
    Ok(if sha.is_empty() { None } else { Some(sha) })
}

/// Run `git stash push --quiet --include-untracked` and return the commit SHA
/// of the stash it created, `None` when nothing was stashed, or an error when
/// the working tree could not be protected.
///
/// `git stash push` exits `0` even when there is nothing to stash, so its
/// exit code cannot be used to detect stash creation. Because the stash
/// stack is shared across all worktrees of a repository (#511), trusting
/// the exit code would let the hook mistake an orphan stash left by
/// another worktree for one it created — and later apply or drop it. We
/// instead compare the top of `refs/stash` before and after: a new stash
/// exists iff the top SHA changed.
///
/// `--include-untracked` keeps the original content of untracked files
/// in the stash, so the hook can detect a command that changes one (#624).
pub(super) fn stash_push() -> Result<Option<String>, String> {
    super::merge_state::preserve(stash_push_inner)
}

fn stash_push_inner() -> Result<Option<String>, String> {
    let head = Command::new("git")
        .args(["rev-parse", "--verify", "--quiet", "HEAD"])
        .output()
        .map_err(|error| format!("failed to inspect HEAD before fix mode: {error}"))?;
    if !head.status.success() {
        return if head.status.code() == Some(1) {
            Ok(None)
        } else {
            Err("failed to inspect HEAD before fix mode".to_string())
        };
    }
    let before = stash_top()?;
    let status = Command::new("git")
        .args(["stash", "push", "--quiet", "--include-untracked"])
        .status()
        .map_err(|error| format!("failed to protect unstaged changes: {error}"))?;
    if !status.success() {
        return Err("failed to protect unstaged changes with git stash".to_string());
    }
    let after = stash_top()?;
    if after.is_some() && after != before {
        Ok(after)
    } else {
        Ok(None)
    }
}

/// Get the new names of any files staged as renames.
///
/// Returns the raw new file paths from renames. Used to unstage renames before
/// the stash dance to prevent corruption (#387), except for targets that
/// collide with a rename source (see [`super::case_collision::without_colliding_renames`]). Also
/// used to re-stage every rename target after the dance.
pub(super) fn fetch_staged_rename_targets() -> Result<Vec<String>, String> {
    git_paths(
        &["diff", "--cached", "--diff-filter=R", "--name-only", "-z"],
        "failed to inspect staged renames",
    )
}

/// Get the old names of files staged as renames.
///
/// These paths become staged deletions while the non-colliding rename
/// targets are temporarily unstaged, so callers preserve them with the
/// deletion inventory captured before mutating the index. They also identify
/// colliding renames (see [`super::case_collision::without_colliding_renames`]).
pub(super) fn fetch_staged_rename_sources() -> Result<Vec<String>, String> {
    let output = git_output(
        &["diff", "--cached", "--diff-filter=R", "--name-status", "-z"],
        "failed to inspect staged renames",
    )?;
    // With `-z` every record is `R<score>`, the source, and the target, each
    // ended by a NUL byte. The filter keeps only renames.
    let fields: Vec<String> = output
        .split(|byte| *byte == 0)
        .filter(|field| !field.is_empty())
        .map(|field| String::from_utf8_lossy(field).into_owned())
        .collect();
    let (records, _) = fields.as_chunks::<3>();
    Ok(records
        .iter()
        .filter(|record| record[0].starts_with('R'))
        .map(|record| record[1].clone())
        .collect())
}

/// A Git command that reads every path argument as a literal name.
///
/// The environment variable has the effect of `--literal-pathspecs` and keeps
/// the subcommand as the first argument.
///
/// A staged name such as `a*.txt` or `[ab].txt` is a pathspec pattern for
/// Git by default, and would match unrelated files (#606).
pub(super) fn literal_git() -> Command {
    let mut command = Command::new("git");
    command.env("GIT_LITERAL_PATHSPECS", "1");
    command
}

/// Stop before any change when a staged path is not valid UTF-8.
///
/// Fix mode keeps staged paths as `String` and gives them back to Git. A
/// name that is not valid UTF-8 would come back under another name, so the
/// staged change would be restored wrongly. Such names are not supported.
pub(super) fn ensure_utf8_staged_paths() -> Result<(), String> {
    let output = git_output(
        &["diff", "--cached", "--name-only", "--no-renames", "-z"],
        "failed to inspect staged files",
    )?;
    match first_non_utf8_path(&output) {
        Some(path) => Err(format!(
            "fix mode (~) does not support file names that are not valid UTF-8: {path}"
        )),
        None => Ok(()),
    }
}

/// Return the first NUL-separated record of `output` that is not valid UTF-8,
/// with each invalid byte shown as a replacement character.
fn first_non_utf8_path(output: &[u8]) -> Option<String> {
    output
        .split(|byte| *byte == 0)
        .find(|record| std::str::from_utf8(record).is_err())
        .map(|record| String::from_utf8_lossy(record).into_owned())
}

fn git_output(args: &[&str], failure: &str) -> Result<Vec<u8>, String> {
    let output = Command::new("git")
        .args(args)
        .output()
        .map_err(|error| format!("{failure}: {error}"))?;
    if !output.status.success() {
        return Err(failure.to_string());
    }
    Ok(output.stdout)
}

/// Run Git with `-z` output and split it into raw paths. The caller passes
/// `-z`, so Git does not quote a name (#606).
fn git_paths(args: &[&str], failure: &str) -> Result<Vec<String>, String> {
    Ok(git_output(args, failure)?
        .split(|byte| *byte == 0)
        .filter(|field| !field.is_empty())
        .map(|field| String::from_utf8_lossy(field).into_owned())
        .collect())
}

/// Temporarily unstage renamed files by restoring only the new names from
/// the HEAD. This prevents git stash from corrupting the rename.
///
/// `rename_targets` are relative to `root`, the top of the work tree, where
/// the command runs.
///
/// Returns `true` on success, `false` on failure.
pub(super) fn unstage_renames(root: &Path, rename_targets: &[String]) -> bool {
    if rename_targets.is_empty() {
        return true;
    }
    let mut cmd = literal_git();
    cmd.current_dir(root);
    cmd.args(["restore", "--staged", "--"]);
    for f in rename_targets {
        cmd.arg(f);
    }
    matches!(cmd.status(), Ok(s) if s.success())
}

/// Re-stage rename targets after the stash dance.
///
/// Targets that were temporarily unstaged are added back. Targets that stayed
/// staged (colliding renames) are added again. The command stages the whole
/// work tree content of each target, so the caller must put unstaged edits
/// back only after it ran (see [`super::unstaged`], #607).
///
/// `rename_targets` are relative to `root`, the top of the work tree, where
/// the command runs.
///
/// Returns an error when Git cannot restore the original staged rename state.
pub(super) fn restage_renames(root: &Path, rename_targets: &[String]) -> Result<(), String> {
    if rename_targets.is_empty() {
        return Ok(());
    }
    let mut command = literal_git();
    command.current_dir(root);
    command.args(["add", "--"]);
    for target in rename_targets {
        command.arg(target);
    }
    match command.status() {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(format!(
            "failed to re-stage renamed files (exit {})",
            status.code().unwrap_or(-1)
        )),
        Err(error) => Err(format!("failed to re-stage renamed files: {error}")),
    }
}

/// Apply the stash identified by `stash_sha` to the working tree.
///
/// Applies the exact commit this hook created, never the positional
/// `stash@{0}`, so a stash left on the shared worktree stash stack by
/// another worktree is never applied (#511). Restores merge metadata on failure.
pub(super) fn stash_apply(stash_sha: &str) -> Result<(), String> {
    super::merge_state::preserve(|| {
        let status = Command::new("git")
            .args(["stash", "apply", "--quiet", stash_sha])
            .status()
            .map_err(|error| format!("failed to apply fix-mode stash: {error}"))?;
        if status.success() {
            Ok(())
        } else {
            Err("stash apply failed — working tree has conflicting unstaged changes".to_owned())
        }
    })
}

/// Drop the hook's own stash entry, identified by `stash_sha`.
///
/// Only drops when that commit is still the top of the shared stash stack,
/// so a stash created by another worktree is never dropped (#511). Returns an
/// error if the entry is no longer on top or the drop fails.
pub(super) fn stash_drop(stash_sha: &str) -> Result<(), String> {
    if stash_top()?.as_deref() != Some(stash_sha) {
        return Err(
            "fix-mode stash is no longer at the top of the stash stack — leaving it in place"
                .to_string(),
        );
    }
    let status = Command::new("git")
        .args(["stash", "drop", "--quiet"])
        .status()
        .map_err(|error| format!("failed to drop fix-mode stash: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("failed to drop fix-mode stash — stash entry may remain".to_string())
    }
}

/// Re-stage the given files after a formatter has run.
///
/// Runs `git add -- <files>` to pick up any formatting changes.
/// Files that no longer exist on disk are skipped with a warning to
/// prevent a formatter-caused deletion from being silently staged (#279).
/// A symbolic link counts as existing even when its target is missing, so a
/// staged dangling link is staged again (#633).
///
/// `files` are relative to `root`, the top of the work tree, where the
/// command runs, so the hook can run in a subdirectory (#638).
///
/// Returns an error if the command fails. A failure means formatted changes
/// would be silently lost — callers must treat this as fatal.
pub(super) fn restage_files(root: &Path, files: &[String]) -> Result<(), String> {
    if files.is_empty() {
        return Ok(());
    }
    let mut existing: Vec<&String> = Vec::new();
    for f in files {
        if root.join(f).symlink_metadata().is_ok() {
            existing.push(f);
        } else {
            ui::warning(&format!("{f} was deleted by formatter — skipping restage"));
        }
    }
    if existing.is_empty() {
        return Ok(());
    }
    let mut cmd = literal_git();
    cmd.current_dir(root).arg("add").arg("--");
    for f in &existing {
        cmd.arg(f);
    }
    match cmd.status() {
        Ok(s) if s.success() => Ok(()),
        Ok(s) => {
            let code = s.code().unwrap_or(-1);
            Err(format!(
                "git add failed (exit {code}) — formatted changes may be lost"
            ))
        }
        Err(e) => Err(format!("git add failed after fix-mode formatting: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::first_non_utf8_path;

    #[test]
    fn valid_utf8_records_are_accepted() {
        assert_eq!(first_non_utf8_path(b""), None);
        assert_eq!(
            first_non_utf8_path("caf\u{e9}.txt\0a b.txt\0".as_bytes()),
            None
        );
    }

    #[test]
    fn the_first_invalid_record_is_reported() {
        assert_eq!(
            first_non_utf8_path(b"ok.txt\0bad\xff.txt\0worse\xfe.txt\0"),
            Some("bad\u{fffd}.txt".to_string())
        );
    }
}
