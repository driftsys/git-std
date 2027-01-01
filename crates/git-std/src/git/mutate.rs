//! Mutable git operations implemented via `git` CLI subprocess calls.

use std::path::{Path, PathBuf};
use std::process::Command;

use super::cmd::{GitError, git, git_ok, git_success};

/// Return the working directory (top-level) of the repository.
pub fn workdir(dir: &Path) -> Result<PathBuf, GitError> {
    let output = git(dir, &["rev-parse", "--show-toplevel"])?;
    Ok(PathBuf::from(output))
}

/// Tracked files with unstaged changes, relative to the repository root.
pub fn unstaged_files(dir: &Path) -> Result<Vec<String>, GitError> {
    Ok(git(dir, &["diff", "--name-only", "-z"])?
        .split_terminator('\0')
        .map(str::to_owned)
        .collect())
}

/// Stage the given files. Files that do not exist on disk are silently
/// skipped (matching the previous git2 behavior). An untracked file that Git
/// ignores is skipped too: the release does not contain it.
pub fn stage_files(dir: &Path, paths: &[&str]) -> Result<(), GitError> {
    let (mut tracked, mut untracked) = (Vec::new(), Vec::new());
    // Ask for each path as an argument: Git changes the form of an accent only there. A
    // name such as `:x.txt` is not a pattern.
    for path in paths.iter().filter(|path| dir.join(path).exists()) {
        let query = ["--literal-pathspecs", "ls-files", "--error-unmatch", "--"];
        if git_success(dir, &[&query[..], &[path]].concat())? {
            tracked.push(*path);
        } else if !is_ignored(dir, &format!("./{path}")) {
            untracked.push(*path);
        }
    }
    if !tracked.is_empty() {
        let update = ["--literal-pathspecs", "add", "--update", "--"];
        git_ok(dir, &[&update[..], &tracked].concat())?;
    }
    if !untracked.is_empty() {
        let add = ["--literal-pathspecs", "add", "--"];
        git_ok(dir, &[&add[..], &untracked].concat())?;
    }
    Ok(())
}

/// Stage the untracked files `paths`. Git refuses an ignored one.
pub fn add(dir: &Path, paths: &[&str]) -> Result<(), GitError> {
    if paths.is_empty() {
        return Ok(());
    }
    git_ok(dir, &[&["add", "--"], paths].concat())
}

/// Stage the changes and removals of the tracked files `paths`, also of those in an
/// ignored directory, which `git add` without `--update` refuses.
pub fn add_tracked(dir: &Path, paths: &[&str]) -> Result<(), GitError> {
    if paths.is_empty() {
        return Ok(());
    }
    git_ok(dir, &[&["add", "--update", "--"], paths].concat())
}

/// Whether the index has the file `path`, and not only files below a directory of
/// this name.
pub fn is_tracked(dir: &Path, path: &str) -> bool {
    git(dir, &["ls-files", "-z", "--", path])
        .is_ok_and(|names| names.split('\0').any(|name| name == path))
}

/// Whether `path` is an untracked file that Git does not ignore.
pub fn is_untracked(dir: &Path, path: &str) -> bool {
    let args = [
        "ls-files",
        "-z",
        "--others",
        "--exclude-standard",
        "--",
        path,
    ];
    git(dir, &args).is_ok_and(|names| names.split('\0').any(|name| name == path))
}

/// Whether Git ignores the untracked file `path`. A tracked file is never
/// ignored.
pub fn is_ignored(dir: &Path, path: &str) -> bool {
    git_success(dir, &["check-ignore", "--quiet", "--", path]).unwrap_or(false)
}

/// Stage all tracked modified files (`git add -u`).
pub fn stage_tracked_modified(dir: &Path) -> Result<(), GitError> {
    git_ok(dir, &["add", "-u"])
}

/// Flags that change how `git commit` records a commit.
#[derive(Debug, Default, Clone, Copy)]
pub struct CommitFlags {
    /// Replace the previous commit (`--amend`).
    pub amend: bool,
    /// GPG-sign the commit (`-S`).
    pub sign: bool,
    /// Record a commit with no staged changes (`--allow-empty`).
    pub allow_empty: bool,
}

/// Build the `git` arguments (without the leading `git`) for a commit.
pub fn commit_args<'a>(message: &'a str, flags: &CommitFlags) -> Vec<&'a str> {
    let mut args = vec!["commit"];
    if flags.sign {
        args.push("-S");
    }
    if flags.amend {
        args.push("--amend");
    }
    if flags.allow_empty {
        args.push("--allow-empty");
    }
    args.extend(["-m", message]);
    args
}

/// Create a commit with the given message and flags.
pub fn commit_with_flags(dir: &Path, message: &str, flags: &CommitFlags) -> Result<(), GitError> {
    git_ok(dir, &commit_args(message, flags))
}

/// Create an annotated tag.
pub fn create_annotated_tag(dir: &Path, name: &str, message: &str) -> Result<(), GitError> {
    git_ok(dir, &["tag", "-a", name, "-m", message])
}

/// Create a GPG-signed annotated tag.
pub fn create_signed_tag(dir: &Path, name: &str, message: &str) -> Result<(), GitError> {
    git_ok(dir, &["tag", "-s", "-a", name, "-m", message])
}

/// Return `true` if the working tree has uncommitted changes.
pub fn is_working_tree_dirty(dir: &Path) -> Result<bool, GitError> {
    let output = git(
        dir,
        &[
            "status",
            "--porcelain",
            "--untracked-files=all",
            "--ignore-submodules=none",
        ],
    )?;
    if !output.is_empty() {
        return Ok(true);
    }
    let entries = git(dir, &["ls-files", "--stage", "-z", "--", ":/"])?;
    if !entries
        .split('\0')
        .any(|entry| entry.starts_with("160000 "))
    {
        return Ok(false);
    }
    // Each initialized submodule has its own status and ignore configuration.
    // Checking each repository explicitly also exposes hidden nested changes.
    let submodules = git(
        dir,
        &[
            "submodule",
            "foreach",
            "--quiet",
            "--recursive",
            "git status --porcelain --untracked-files=all --ignore-submodules=none",
        ],
    )?;
    Ok(!submodules.is_empty())
}

/// Create a new branch at HEAD.
pub fn create_branch(dir: &Path, name: &str) -> Result<(), GitError> {
    git_ok(dir, &["branch", name])
}

/// Return `true` if the given branch exists.
pub fn branch_exists(dir: &Path, name: &str) -> Result<bool, GitError> {
    let refspec = format!("refs/heads/{name}");
    git_success(dir, &["rev-parse", "--verify", &refspec])
}

/// Check out an existing branch.
pub fn checkout_branch(dir: &Path, name: &str) -> Result<(), GitError> {
    git_ok(dir, &["checkout", name])
}

/// Push the current branch and its tags to the given remote with `--follow-tags`.
/// The remote accepts all of them or none.
///
/// `--follow-tags` leaves out a tag that the remote already has, without an
/// error: see [`first_tag_on_remote`]. The tags are not refspecs of the push,
/// because Git would also use these refspecs for submodules.
pub fn push_follow_tags(dir: &Path, remote: &str) -> Result<(), GitError> {
    git_ok(dir, &["push", "--atomic", "--follow-tags", remote, "HEAD"])
}

/// The first of `tags` that a push to `remote` would leave out or reject, because
/// a push URL already has it on another object.
///
/// A dry run of the push gives the answer, so that Git uses the same URLs,
/// settings and access rights as in the push.
pub fn first_tag_on_remote<'a>(
    dir: &Path,
    remote: &str,
    tags: &[&'a str],
) -> Result<Option<&'a str>, GitError> {
    let refspecs: Vec<String> = tags
        .iter()
        .map(|tag| format!("refs/tags/{tag}:refs/tags/{tag}"))
        .collect();
    let output = Command::new("git")
        .current_dir(dir)
        .args(["push", "--dry-run", "--porcelain", "--no-verify"])
        .args(["--no-follow-tags", "--recurse-submodules=no", remote])
        .args(&refspecs)
        .output()
        .map_err(|e| GitError {
            message: format!("failed to run git: {e}"),
        })?;
    // One line for each ref: a flag, the refspec and a summary.
    let report = String::from_utf8_lossy(&output.stdout);
    let is_rejected = |refspec: &str| {
        let start = format!("!\t{refspec}\t");
        report.lines().any(|line| line.starts_with(&start))
    };
    let mut names = tags.iter().zip(&refspecs);
    if let Some((tag, _)) = names.find(|(_, refspec)| is_rejected(refspec)) {
        return Ok(Some(tag));
    }
    if !output.status.success() {
        let message = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(GitError { message });
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commit_args_default() {
        let args = commit_args("fix: x", &CommitFlags::default());
        assert_eq!(args, ["commit", "-m", "fix: x"]);
    }

    #[test]
    fn commit_args_allow_empty() {
        let flags = CommitFlags {
            allow_empty: true,
            ..CommitFlags::default()
        };
        assert_eq!(
            commit_args("fix: x", &flags),
            ["commit", "--allow-empty", "-m", "fix: x"]
        );
    }

    #[test]
    fn commit_args_amend_sign_allow_empty() {
        let flags = CommitFlags {
            amend: true,
            sign: true,
            allow_empty: true,
        };
        assert_eq!(
            commit_args("fix: x", &flags),
            ["commit", "-S", "--amend", "--allow-empty", "-m", "fix: x"]
        );
    }
}
