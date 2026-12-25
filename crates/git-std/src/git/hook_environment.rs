//! The work tree of a command that a hook of a linked worktree starts.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

static ADDED_WORK_TREE: AtomicBool = AtomicBool::new(false);

/// Set `GIT_WORK_TREE` if Git started this process in a hook of a linked worktree
/// and the current directory is below the root of that worktree.
///
/// Git sets `GIT_DIR` but not `GIT_WORK_TREE` in such a hook, and then takes the
/// current directory as the root of the work tree.
///
/// # Safety
///
/// No other thread may run, because this changes the environment of the process.
pub unsafe fn complete_hook_environment() {
    if std::env::var_os("GIT_WORK_TREE").is_some() {
        return;
    }
    let Some(git_dir) = std::env::var_os("GIT_DIR") else {
        return;
    };
    let Ok(current_dir) = std::env::current_dir() else {
        return;
    };
    if let Some(root) = root_of_linked_worktree(&current_dir.join(git_dir), &current_dir) {
        // SAFETY: the caller guarantees that no other thread runs.
        unsafe { std::env::set_var("GIT_WORK_TREE", root) };
        ADDED_WORK_TREE.store(true, Ordering::Relaxed);
    }
}

/// Remove `GIT_WORK_TREE` from the environment of a command of the user if
/// [`complete_hook_environment`] added it: the command can go to another
/// repository, and expects only the variables that Git sets.
pub fn remove_added_work_tree(command: &mut Command) {
    if ADDED_WORK_TREE.load(Ordering::Relaxed) {
        command.env_remove("GIT_WORK_TREE");
    }
}

/// The root of the linked worktree of `git_dir`, if `current_dir` is below it.
///
/// Only the Git directory of a linked worktree has both files read here.
fn root_of_linked_worktree(git_dir: &Path, current_dir: &Path) -> Option<PathBuf> {
    if !git_dir.join("commondir").is_file() {
        return None;
    }
    let dot_git = std::fs::read_to_string(git_dir.join("gitdir")).ok()?;
    // The path can be relative to the Git directory.
    let root = git_dir
        .join(dot_git.trim_end_matches(['\r', '\n']))
        .parent()?
        .to_path_buf();
    let canonical_root = root.canonicalize().ok()?;
    let current_dir = current_dir.canonicalize().ok()?;
    // Git also passes `GIT_DIR` to a command that goes to a nested repository.
    let is_below = current_dir != canonical_root && current_dir.starts_with(&canonical_root);
    let is_in_nested_repository = current_dir
        .ancestors()
        .take_while(|dir| *dir != canonical_root)
        .any(|dir| dir.join(".git").exists());
    (is_below && !is_in_nested_repository).then_some(root)
}
