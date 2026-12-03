//! Warn that fix mode cannot back up untracked files before the first commit
//! (#634).
//!
//! `git stash` needs a commit, so in a repository without one the hook makes
//! no stash. Before the first commit every tracked path is staged, and the
//! unstaged edits of staged files are saved by [`super::unstaged`]. Untracked
//! files are the only content that nothing saves, so a command that changes
//! one changes it permanently. The hook warns about that before the commands
//! run.

use std::process::Command;

use crate::app::OutputFormat;
use crate::ui;

/// Print one warning when HEAD has no commit and the work tree has untracked
/// files that are not ignored.
///
/// Prints nothing in JSON mode, and nothing when Git cannot answer: the
/// warning is advice, so it does not change the result of the hook.
pub(super) fn warn_about_untracked_files(format: OutputFormat) {
    if format == OutputFormat::Json || !is_head_unborn() || !has_untracked_files() {
        return;
    }
    ui::warning(
        "fix mode cannot back up untracked files before the first commit; a command that \
         changes one changes it permanently",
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

/// Whether the work tree has an untracked file that is not ignored. The
/// output is read as raw bytes, so a file name that is not valid UTF-8 counts
/// too.
fn has_untracked_files() -> bool {
    Command::new("git")
        .args(["ls-files", "--others", "--exclude-standard", "-z", ":/"])
        .output()
        .is_ok_and(|output| output.status.success() && !output.stdout.is_empty())
}
