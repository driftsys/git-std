//! The environment that Git gives to a hook.

use std::ffi::OsString;
use std::path::Path;
use std::process::Command;
use std::sync::OnceLock;

static REMOVED_GIT_DIR: OnceLock<OsString> = OnceLock::new();

/// Remove `GIT_DIR`, as Git sets it in a hook, if the work tree has a `.git` file
/// and Git finds the same repository without the variable. `GIT_DIR` stays if
/// `GIT_WORK_TREE` or `GIT_CEILING_DIRECTORIES` is set.
///
/// Git sets `GIT_DIR` but not `GIT_WORK_TREE` in such a hook. A Git command then
/// takes its current directory as the root of the work tree, which is wrong in a
/// subdirectory.
///
/// # Safety
///
/// No other thread may run, because this changes the environment of the process.
pub unsafe fn complete_hook_environment() {
    // With these variables, Git can find another root, or none.
    let others = ["GIT_WORK_TREE", "GIT_CEILING_DIRECTORIES"];
    if others.iter().any(|name| std::env::var_os(name).is_some()) {
        return;
    }
    let Some(git_dir) = std::env::var_os("GIT_DIR") else {
        return;
    };
    let Ok(current_dir) = std::env::current_dir() else {
        return;
    };
    if is_found_through_file(&current_dir.join(&git_dir), &current_dir) {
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

/// Whether Git finds `git_dir` from `current_dir` through a `.git` file, as in a
/// linked worktree, a submodule or a repository with a separate Git directory.
fn is_found_through_file(git_dir: &Path, current_dir: &Path) -> bool {
    // The first `.git` can be the one of a nested repository.
    let Some(dot_git) = current_dir
        .ancestors()
        .map(|dir| dir.join(".git"))
        .find(|path| path.exists())
    else {
        return false;
    };
    let Ok(text) = std::fs::read_to_string(&dot_git) else {
        return false;
    };
    let Some(target) = text.strip_prefix("gitdir: ") else {
        return false;
    };
    // The path can be relative to the directory of the file.
    let target = dot_git.with_file_name(target.trim_end_matches(['\r', '\n']));
    match (target.canonicalize(), git_dir.canonicalize()) {
        (Ok(target), Ok(git_dir)) => target == git_dir,
        _ => false,
    }
}
