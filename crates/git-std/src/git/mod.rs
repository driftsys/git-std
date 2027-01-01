//! Git operations implemented via `git` CLI subprocess calls.
//!
//! This module replaces the previous `git2`-based implementation with direct
//! calls to the `git` binary, removing the C dependency on libgit2.

pub(crate) mod cmd;
mod history;
mod hook_environment;
mod mutate;
mod query;
pub(crate) mod shallow;
mod tag;
mod tag_case;

pub use cmd::GitError;
pub use history::{Commit, history};
pub use hook_environment::{complete_hook_environment, resolve_work_tree, restore_git_dir};
pub use mutate::{
    CommitFlags, add, add_tracked, branch_exists, checkout_branch, commit_with_flags,
    create_annotated_tag, create_branch, create_signed_tag, first_tag_on_remote, is_ignored,
    is_tracked, is_untracked, is_working_tree_dirty, push_follow_tags, stage_files,
    stage_tracked_modified, unstaged_files, workdir,
};
pub use query::{
    commit_date, config_value, current_branch, detect_host, head_oid, push_remote,
    range_has_commits, repo_name_from_remote, resolve_rev, short_status, staged_diff, staged_files,
    symbolic_full_name, tracked_files, walk_commits, walk_commits_for_path, walk_range,
    walk_untagged,
};
pub use tag::{
    collect_commit_tags, collect_tags, find_latest_calver_tag, highest_version_tag,
    is_valid_tag_name, retain_releases, tagged_history, tags_in_history,
};
pub(crate) mod release_refs;
pub use tag_case::{
    CaseCollision, case_collision, collision_directories, ignores_letter_case, tag_directory_error,
};
