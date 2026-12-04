//! Warn that fix mode cannot back up untracked or intent-to-add files before
//! the first commit (#634, #641).
//!
//! `git stash` needs a commit, so in a repository without one the hook makes
//! no stash. Before the first commit every tracked path is staged, and the
//! unstaged edits of staged files are saved by [`super::unstaged`]. Nothing
//! saves untracked files, and nothing saves intent-to-add entries
//! (`git add -N`), whose content is only in the work tree. A command that
//! changes one of them changes it permanently. The hook warns about that
//! before the commands run.

use std::path::Path;
use std::process::Command;

use crate::app::OutputFormat;
use crate::ui;

/// Print one warning when HEAD has no commit and the work tree has untracked
/// files that are not ignored, or intent-to-add entries.
///
/// `root` is the top of the work tree.
///
/// Prints nothing in JSON mode, and nothing when Git cannot answer: the
/// warning is advice, so it does not change the result of the hook.
pub(super) fn warn_about_unprotected_files(format: OutputFormat, root: &Path) {
    if format == OutputFormat::Json
        || !is_head_unborn()
        || !(has_untracked_files(root) || has_intent_to_add_files(root))
    {
        return;
    }
    ui::warning(
        "fix mode cannot back up untracked or intent-to-add files before the first commit; \
         a command that changes one changes it permanently",
    );
}

/// Whether HEAD names a branch without a commit.
///
/// `git rev-parse --verify --quiet` exits with 1 when the revision does not
/// exist; any other failure is not taken as an unborn HEAD.
fn is_head_unborn() -> bool {
    Command::new("git")
        .args(["rev-parse", "--verify", "--quiet", "HEAD"])
        .output()
        .is_ok_and(|output| output.status.code() == Some(1))
}

/// Whether the work tree under `root` has an untracked file that is not
/// ignored. The command runs in `root`, so it lists the whole work tree from
/// any current directory. The output is read as raw bytes, so a file name
/// that is not valid UTF-8 counts too.
fn has_untracked_files(root: &Path) -> bool {
    Command::new("git")
        .current_dir(root)
        .args(["ls-files", "--others", "--exclude-standard", "-z"])
        .output()
        .is_ok_and(|output| output.status.success() && !output.stdout.is_empty())
}

/// Whether the index has an intent-to-add entry (`git add -N`). Git lists such
/// an entry as an added file in the diff of the work tree against the index.
/// The command runs in `root`, so it covers the whole work tree.
fn has_intent_to_add_files(root: &Path) -> bool {
    Command::new("git")
        .current_dir(root)
        .args([
            "diff",
            "--name-only",
            "--no-renames",
            "--diff-filter=A",
            "-z",
        ])
        .output()
        .is_ok_and(|output| output.status.success() && !output.stdout.is_empty())
}
