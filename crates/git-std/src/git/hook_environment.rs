//! The work tree of a command that a hook of a linked worktree starts.

use std::ffi::OsString;
use std::path::Path;
use std::process::Command;
use std::sync::OnceLock;

static REMOVED_GIT_DIR: OnceLock<OsString> = OnceLock::new();

/// Remove `GIT_DIR` if Git started this process in a hook of a linked worktree
/// and Git finds the same repository without it.
///
/// Git sets `GIT_DIR` but not `GIT_WORK_TREE` in such a hook. A Git command then
/// takes its current directory as the root of the work tree, which is wrong in a
/// subdirectory.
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
    if is_in_linked_worktree(&current_dir.join(&git_dir), &current_dir) {
        // SAFETY: the caller guarantees that no other thread runs.
        unsafe { std::env::remove_var("GIT_DIR") };
        REMOVED_GIT_DIR.get_or_init(|| git_dir);
    }
}

/// Give a command of the user the `GIT_DIR` that Git set for the hook.
pub fn restore_git_dir(command: &mut Command) {
    if let Some(git_dir) = REMOVED_GIT_DIR.get() {
        command.env("GIT_DIR", git_dir);
    }
}

/// Whether `git_dir` belongs to a linked worktree and `current_dir` is in it.
///
/// Only the Git directory of a linked worktree has both files read here.
fn is_in_linked_worktree(git_dir: &Path, current_dir: &Path) -> bool {
    if !git_dir.join("commondir").is_file() {
        return false;
    }
    let Ok(dot_git) = std::fs::read_to_string(git_dir.join("gitdir")) else {
        return false;
    };
    // The path can be relative to the Git directory.
    let dot_git = git_dir.join(dot_git.trim_end_matches(['\r', '\n']));
    let (Ok(dot_git), Ok(current_dir)) = (dot_git.canonicalize(), current_dir.canonicalize())
    else {
        return false;
    };
    // The first `.git` above the current directory can be of a nested repository.
    current_dir
        .ancestors()
        .map(|dir| dir.join(".git"))
        .find(|path| path.exists())
        .is_some_and(|path| path == dot_git)
}
