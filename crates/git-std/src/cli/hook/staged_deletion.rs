//! Paths staged as deleted whose file is still in the work tree (#632).
//!
//! `git rm --cached` stages a deletion and keeps the file, which is then
//! untracked. A rename source that the user creates again after `git mv` is
//! in the same state. `git stash push --include-untracked` saves such a file
//! twice: in the work tree commit of the stash, because the path differs from
//! HEAD, and in its untracked part (`<stash>^3`). The push then resets the
//! work tree to HEAD, which writes the committed file back to the path.
//!
//! `git stash apply` first merges the work tree commit, which writes the
//! file again when its content differs from HEAD, and then restores the
//! untracked files, which it refuses to write over an existing file. Before
//! the apply, the hook therefore stages the content of the work tree commit
//! for such a path, so that the merge has nothing to change, and removes the
//! copy that the push wrote. That copy holds only the committed content, so
//! removing it loses nothing. The apply then writes the file from the
//! untracked part, and the hook stages the deletion again directly after the
//! apply, before the commands run ([`super::stash::restage_deletions`]). The
//! index therefore holds the stash content of the path only while the stash
//! is applied, and a run that is stopped during a command leaves the deletion
//! staged.
//!
//! Only paths in the untracked part are changed. An ignored file is not in
//! it: the merge restores it, and removing it would lose it.
//!
//! The file can have another case than the deleted path (#640): after
//! `git rm --cached notes.txt` the file is renamed to `Notes.txt`, or after
//! `git mv old.txt new.txt` a new file `Old.txt` is created. On a
//! case-insensitive filesystem the copy that the push wrote back is that same
//! file, so the untracked part names a file that the apply refuses in the same
//! way. A deleted path therefore also matches an untracked name that differs
//! only in case when both names lead to one file on disk. On a case-sensitive
//! filesystem they are two files, and the path is left alone: an ignored file
//! at the deleted path is not in the untracked part and must stay.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use super::stash::literal_git;

/// Prepare the apply of the stash `stash_sha` for the staged deletions whose
/// file the stash also holds as an untracked file.
///
/// Returns those paths. The caller must stage their deletion again directly
/// after the apply.
///
/// `root` is the top of the work tree. The paths from Git are relative to
/// it, and the hook can run in a subdirectory.
pub(super) fn prepare_stash_apply(
    root: &Path,
    stash_sha: &str,
    deletions: &[String],
) -> Result<Vec<String>, String> {
    let untracked = untracked_in_stash(root, stash_sha, deletions)?;
    if untracked.is_empty() {
        return Ok(untracked);
    }
    // The paths go on standard input: a large directory has more paths than a
    // command line can hold (#641).
    let mut restore = literal_git();
    restore.args([
        "restore",
        "--staged",
        &format!("--source={stash_sha}"),
        "--pathspec-from-file=-",
        "--pathspec-file-nul",
    ]);
    let status = super::path_input::run_with_paths(restore, root, &untracked)
        .map_err(|error| format!("failed to prepare stash apply: {error}"))?;
    if !status.success() {
        return Err("failed to prepare stash apply for paths staged as deleted".to_string());
    }
    super::work_tree::remove_files(root, &untracked)?;
    Ok(untracked)
}

/// Select the `deletions` that are files in the untracked part of the stash.
fn untracked_in_stash(
    root: &Path,
    stash_sha: &str,
    deletions: &[String],
) -> Result<Vec<String>, String> {
    let untracked_tree = format!("{stash_sha}^3");
    if deletions.is_empty() || !super::outside_changes::has_revision(&untracked_tree)? {
        return Ok(Vec::new());
    }
    let output = literal_git()
        .current_dir(root)
        .args(["ls-tree", "-r", "-z", "--name-only", &untracked_tree])
        .output()
        .map_err(|error| format!("failed to inspect the fix-mode stash: {error}"))?;
    if !output.status.success() {
        return Err("failed to inspect the fix-mode stash".to_string());
    }
    let untracked = split_paths(&output.stdout);
    Ok(select(root, deletions, &untracked))
}

fn split_paths(output: &[u8]) -> HashSet<&[u8]> {
    output
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
        .collect()
}

/// Keep the `deletions` that are in `untracked`, in their order.
///
/// A deletion also matches an untracked name that differs only in case when
/// the two names lead to one file under `root`: on a case-insensitive
/// filesystem the untracked name is then the copy that the push wrote back.
fn select(root: &Path, deletions: &[String], untracked: &HashSet<&[u8]>) -> Vec<String> {
    let wanted: HashSet<String> = deletions.iter().map(|path| path.to_lowercase()).collect();
    let mut by_lowercase: HashMap<String, Vec<&str>> = HashMap::new();
    for name in untracked
        .iter()
        .filter_map(|name| std::str::from_utf8(name).ok())
    {
        let lowercase = name.to_lowercase();
        if wanted.contains(&lowercase) {
            by_lowercase.entry(lowercase).or_default().push(name);
        }
    }
    deletions
        .iter()
        .filter(|path| {
            untracked.contains(path.as_bytes())
                || by_lowercase
                    .get(&path.to_lowercase())
                    .is_some_and(|names| names.iter().any(|name| is_same_file(root, path, name)))
        })
        .cloned()
        .collect()
}

/// Whether the names `first` and `second` under `root` lead to one file.
/// Both must exist; a name that does not exist leads to no file.
fn is_same_file(root: &Path, first: &str, second: &str) -> bool {
    match (
        std::fs::canonicalize(root.join(first)),
        std::fs::canonicalize(root.join(second)),
    ) {
        (Ok(first), Ok(second)) => first == second,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::{select, split_paths};

    #[test]
    fn select_keeps_deletions_in_the_untracked_part() {
        let root = tempfile::tempdir().unwrap();
        let untracked = split_paths(b"notes.txt\0dir/new.txt\0");
        let deletions = ["gone.txt", "dir/new.txt", "notes.txt", "dir"].map(String::from);

        assert_eq!(
            select(root.path(), &deletions, &untracked),
            ["dir/new.txt", "notes.txt"]
        );
    }

    /// Whether the filesystem under `root` treats `Probe.txt` and `probe.txt`
    /// as one name.
    fn is_case_insensitive(root: &std::path::Path) -> bool {
        std::fs::write(root.join("Probe.txt"), "x").unwrap();
        let is_one_name = root.join("probe.txt").exists();
        std::fs::remove_file(root.join("Probe.txt")).unwrap();
        is_one_name
    }

    /// The deleted path `notes.txt` and the untracked name `Notes.txt` match
    /// when the filesystem makes them one file, and only then.
    #[test]
    fn select_matches_a_name_that_differs_only_in_case_when_it_is_one_file() {
        let root = tempfile::tempdir().unwrap();
        let is_one_file = is_case_insensitive(root.path());
        std::fs::write(root.path().join("notes.txt"), "x").unwrap();
        let untracked = split_paths(b"Notes.txt\0");
        let deletions = ["notes.txt".to_string()];

        let selected = select(root.path(), &deletions, &untracked);

        assert_eq!(selected.len(), usize::from(is_one_file));
    }

    /// Two files whose names differ only in case, as on a case-sensitive
    /// filesystem, stay separate: the deleted path is not the untracked one.
    #[test]
    fn select_leaves_two_separate_files_alone() {
        let root = tempfile::tempdir().unwrap();
        if is_case_insensitive(root.path()) {
            return;
        }
        std::fs::write(root.path().join("notes.txt"), "ignored").unwrap();
        std::fs::write(root.path().join("Notes.txt"), "untracked").unwrap();
        let untracked = split_paths(b"Notes.txt\0");
        let deletions = ["notes.txt".to_string()];

        assert!(select(root.path(), &deletions, &untracked).is_empty());
    }

    #[test]
    fn select_leaves_a_name_that_differs_only_in_case_when_no_file_exists() {
        let root = tempfile::tempdir().unwrap();
        let untracked = split_paths(b"Notes.txt\0");
        let deletions = ["notes.txt".to_string()];

        assert!(select(root.path(), &deletions, &untracked).is_empty());
    }
}
