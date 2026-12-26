//! The variables that tell Git where the repository is, by hand or in a hook.

use std::ffi::OsString;
use std::path::Path;
use std::process::Command;
use std::sync::OnceLock;

/// The removed `GIT_DIR`, if git-std started at the root of the work tree.
static REMOVED_GIT_DIR: OnceLock<OsString> = OnceLock::new();

/// Make a relative `GIT_WORK_TREE` and `GIT_DIR` absolute if `GIT_WORK_TREE` names
/// another directory than the current one.
///
/// Git reads a relative value from the current directory of each process, and
/// git-std runs its Git commands in the root of the work tree. In that root, the
/// values stay valid and must not change: Git starts hooks there with
/// `GIT_WORK_TREE=.`, and with absolute values, a hook command that changes into
/// another repository would change the files of this one. Without
/// `GIT_WORK_TREE`, as in most hooks, a `GIT_DIR` makes the current directory that
/// root, so a relative value stays valid. This is not so if the repository sets
/// `core.worktree`; that case is not handled.
///
/// # Safety
///
/// No other thread may run, because this changes the environment of the process.
pub unsafe fn resolve_work_tree() {
    let Some(work_tree) = std::env::var_os("GIT_WORK_TREE") else {
        return;
    };
    let root = Path::new(&work_tree).canonicalize();
    let current_dir = std::env::current_dir().and_then(|dir| dir.canonicalize());
    if matches!((root, current_dir), (Ok(root), Ok(dir)) if root == dir) {
        return;
    }
    for name in ["GIT_WORK_TREE", "GIT_DIR"] {
        // An empty value has no absolute path. Git reports it.
        if let Some(Ok(path)) = std::env::var_os(name).map(std::path::absolute) {
            // SAFETY: the caller guarantees that no other thread runs.
            unsafe { std::env::set_var(name, path) };
        }
    }
}

/// Remove `GIT_DIR`, as Git sets it in a hook, if the work tree has a `.git` file
/// and Git finds the same repository without the variable. `GIT_DIR` stays if
/// `GIT_WORK_TREE` is set.
///
/// Git sets `GIT_DIR` but not `GIT_WORK_TREE` in such a hook. A Git command then
/// takes its current directory as the root of the work tree, which is wrong in a
/// subdirectory.
///
/// # Safety
///
/// No other thread may run, because this changes the environment of the process.
pub unsafe fn complete_hook_environment() {
    // Git can find another root with this variable.
    if std::env::var_os("GIT_WORK_TREE").is_some() {
        return;
    }
    let Some(git_dir) = std::env::var_os("GIT_DIR") else {
        return;
    };
    let Ok(current_dir) = std::env::current_dir() else {
        return;
    };
    let path = current_dir.join(&git_dir);
    if is_found_through_file(&path, &current_dir) && is_found_by_git(&path) {
        // SAFETY: the caller guarantees that no other thread runs.
        unsafe { std::env::remove_var("GIT_DIR") };
        // In a subdirectory, a command like `git add -u` would stage the deletion of
        // the files in all other directories.
        if current_dir.join(".git").is_file() {
            REMOVED_GIT_DIR.get_or_init(|| git_dir);
        }
    }
}

/// Give a command of the user the `GIT_DIR` that Git set for the hook, but only at
/// the root of the work tree.
pub fn restore_git_dir(command: &mut Command) {
    if let Some(git_dir) = REMOVED_GIT_DIR.get() {
        command.env("GIT_DIR", git_dir);
    }
}

/// Whether Git finds `git_dir` without the variable. It can refuse a repository,
/// for example because of `safe.bareRepository` or `GIT_CEILING_DIRECTORIES`.
fn is_found_by_git(git_dir: &Path) -> bool {
    let output = Command::new("git")
        .args(["rev-parse", "--absolute-git-dir"])
        .env_remove("GIT_DIR")
        .output();
    let Some(output) = output.ok().filter(|output| output.status.success()) else {
        return false;
    };
    let found = String::from_utf8_lossy(&output.stdout);
    let found = Path::new(found.trim_end_matches(['\r', '\n'])).canonicalize();
    matches!((found, git_dir.canonicalize()), (Ok(found), Ok(git_dir)) if found == git_dir)
}

/// Whether `git_dir` belongs to `current_dir` through a `.git` file, as in a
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
