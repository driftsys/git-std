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
//! Only paths in the untracked part are changed, under their own name or under
//! a name that differs in case (see below). An ignored file is not in it: the
//! merge restores it, and removing it would lose it.
//!
//! The file can have another case than the deleted path (#640): after
//! `git rm --cached notes.txt` the file is renamed to `Notes.txt`, or after
//! `git mv old.txt new.txt` a new file `Old.txt` is created. On a
//! case-insensitive filesystem the copy that the push wrote back is that same
//! file, so the untracked part names a file that the apply refuses in the same
//! way. A deleted path therefore also matches an untracked name that differs
//! only in case when both names are one directory entry. A link is not
//! followed: a link to the deleted path is a separate entry, as is a hard
//! link. On a case-sensitive filesystem the two names are two entries, and the
//! path is left alone: an ignored file at the deleted path is not in the
//! untracked part and must stay.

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

/// Select the `deletions` whose file is in the untracked part of the stash.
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
/// the two names are one directory entry under `root`: on a case-insensitive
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
                    .is_some_and(|names| names.iter().any(|name| is_same_entry(root, path, name)))
        })
        .cloned()
        .collect()
}

/// Whether the names `first` and `second` under `root`, which differ only in
/// case, are one directory entry. Both must exist, and links are not followed.
fn is_same_entry(root: &Path, first: &str, second: &str) -> bool {
    let exists = |name: &str| root.join(name).symlink_metadata().is_ok();
    if !exists(first) || !exists(second) {
        return false;
    }
    let mut directory = root.to_path_buf();
    for (first, second) in first.split('/').zip(second.split('/')) {
        if first != second && !lists_one_of(&directory, first, second) {
            return false;
        }
        directory.push(first);
    }
    true
}

/// Whether `directory` lists exactly one of the names `first` and `second`.
///
/// Both names were found by a lookup, so one listed name means that the
/// filesystem treats them as one. A case-sensitive filesystem lists both. When
/// neither is listed, or the directory cannot be read, the answer is `false`,
/// so that no file is removed.
fn lists_one_of(directory: &Path, first: &str, second: &str) -> bool {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return false;
    };
    let (mut has_first, mut has_second) = (false, false);
    for entry in entries {
        let Ok(entry) = entry else {
            return false;
        };
        let name = entry.file_name();
        has_first |= name == first;
        has_second |= name == second;
    }
    has_first != has_second
}

#[cfg(test)]
mod tests {
    use super::{lists_one_of, select, split_paths};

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

    /// A link to the deleted path is a separate entry, although both names
    /// resolve to one file.
    #[cfg(unix)]
    #[test]
    fn select_leaves_a_link_to_the_deleted_path_alone() {
        let root = tempfile::tempdir().unwrap();
        if is_case_insensitive(root.path()) {
            return;
        }
        std::fs::write(root.path().join("notes.txt"), "ignored").unwrap();
        std::os::unix::fs::symlink("notes.txt", root.path().join("Notes.txt")).unwrap();
        let untracked = split_paths(b"Notes.txt\0");
        let deletions = ["notes.txt".to_string()];

        assert!(select(root.path(), &deletions, &untracked).is_empty());
    }

    /// Two hard links to one file are two entries.
    #[test]
    fn select_leaves_two_hard_links_alone() {
        let root = tempfile::tempdir().unwrap();
        if is_case_insensitive(root.path()) {
            return;
        }
        std::fs::write(root.path().join("notes.txt"), "ignored").unwrap();
        std::fs::hard_link(root.path().join("notes.txt"), root.path().join("Notes.txt")).unwrap();
        let untracked = split_paths(b"Notes.txt\0");
        let deletions = ["notes.txt".to_string()];

        assert!(select(root.path(), &deletions, &untracked).is_empty());
    }

    /// The directory names are compared too: `dir/notes.txt` and
    /// `Dir/notes.txt` are two files.
    #[test]
    fn select_leaves_files_in_two_directories_alone() {
        let root = tempfile::tempdir().unwrap();
        if is_case_insensitive(root.path()) {
            return;
        }
        for directory in ["dir", "Dir"] {
            std::fs::create_dir(root.path().join(directory)).unwrap();
            std::fs::write(root.path().join(directory).join("notes.txt"), "x").unwrap();
        }
        let untracked = split_paths(b"Dir/notes.txt\0");
        let deletions = ["dir/notes.txt".to_string()];

        assert!(select(root.path(), &deletions, &untracked).is_empty());
    }

    /// The deleted path must exist too, not only the untracked name.
    #[test]
    fn select_leaves_a_deleted_path_that_does_not_exist() {
        let root = tempfile::tempdir().unwrap();
        if is_case_insensitive(root.path()) {
            return;
        }
        std::fs::write(root.path().join("Notes.txt"), "x").unwrap();
        let untracked = split_paths(b"Notes.txt\0");
        let deletions = ["notes.txt".to_string()];

        assert!(select(root.path(), &deletions, &untracked).is_empty());
    }

    #[test]
    fn lists_one_of_needs_exactly_one_listed_name_in_a_readable_directory() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("Notes.txt"), "x").unwrap();

        assert!(lists_one_of(root.path(), "notes.txt", "Notes.txt"));
        assert!(lists_one_of(root.path(), "Notes.txt", "notes.txt"));
        assert!(!lists_one_of(root.path(), "other.txt", "Other.txt"));
        let missing = root.path().join("missing");
        assert!(!lists_one_of(&missing, "notes.txt", "Notes.txt"));
    }

    #[test]
    fn select_leaves_a_name_that_differs_only_in_case_when_no_file_exists() {
        let root = tempfile::tempdir().unwrap();
        let untracked = split_paths(b"Notes.txt\0");
        let deletions = ["notes.txt".to_string()];

        assert!(select(root.path(), &deletions, &untracked).is_empty());
    }
}
