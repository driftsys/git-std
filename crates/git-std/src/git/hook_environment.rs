//! The work tree of a command that a hook of a linked worktree starts.

use std::path::{Path, PathBuf};

/// Set `GIT_WORK_TREE` if Git started this process in a hook of a linked worktree
/// and the current directory is below the root of that worktree.
///
/// Git sets `GIT_DIR` but not `GIT_WORK_TREE` in such a hook, and then takes the
/// current directory as the root of the work tree.
///
/// Call this before the process starts a thread.
pub fn complete_hook_environment() {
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
        // SAFETY: the caller guarantees that no other thread reads the environment.
        unsafe { std::env::set_var("GIT_WORK_TREE", root) };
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
    let is_below = current_dir != canonical_root && current_dir.starts_with(&canonical_root);
    is_below.then_some(root)
}
