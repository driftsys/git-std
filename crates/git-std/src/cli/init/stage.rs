//! Staging for `git std init`: exactly the files that this run changed.

use std::collections::BTreeSet;
use std::path::Path;

use crate::{git, ui};

/// Stage the files in `changed`, which this run wrote or removed.
///
/// Names the files that are not staged, because Git ignores them or because
/// `.githooks` is not a directory of this repository. An error is reported.
pub fn stage(root: &Path, changed: &[String]) -> Result<(), ()> {
    let has_hooks = changed.iter().any(|name| is_hook_file(name));
    let foreign_hooks = foreign_hooks_directory(root).filter(|_| has_hooks);
    if let Some(reason) = foreign_hooks {
        ui::info(&format!(
            "{}  files in .githooks not staged, because {reason}",
            ui::warn()
        ));
    }

    let mut ignored: Vec<&str> = Vec::new();
    let mut tracked: Vec<&str> = Vec::new();
    let mut untracked: Vec<&str> = Vec::new();
    for name in changed.iter().collect::<BTreeSet<_>>() {
        if foreign_hooks.is_some() && is_hook_file(name) {
            continue;
        }
        if git::is_tracked(root, name) {
            tracked.push(name);
        } else if root.join(name).symlink_metadata().is_err() {
            // Git refuses the name of a removed file that it does not track.
        } else if git::is_ignored(root, name) {
            ignored.push(name);
        } else {
            untracked.push(name);
        }
    }

    if !ignored.is_empty() {
        let pronoun = if ignored.len() == 1 { "it" } else { "them" };
        ui::info(&format!(
            "{}  not staged, because Git ignores {pronoun}: {}",
            ui::warn(),
            ignored.join(", ")
        ));
    }
    git::add_tracked(root, &tracked)
        .and_then(|()| {
            // The first command must not be repeated: Git then no longer knows the
            // removed files.
            tracked.clear();
            git::add(root, &untracked)
        })
        .map_err(|e| {
            ui::error(&format!("cannot stage files: {e}"));
            ui::hint("correct the cause, then run:");
            // `:/` makes the paths relative to the root, in each directory.
            for (command, names) in [("add --update", tracked), ("add", untracked)] {
                if !names.is_empty() {
                    ui::detail(&format!("git {command} -- :/{}", names.join(" :/")));
                }
            }
        })
}

fn is_hook_file(name: &str) -> bool {
    name.starts_with(".githooks/")
}

/// Why Git cannot stage a file below `.githooks` from this repository, if so.
fn foreign_hooks_directory(root: &Path) -> Option<&'static str> {
    let hooks_dir = root.join(".githooks");
    if hooks_dir.is_symlink() {
        Some("it is a link")
    } else if hooks_dir.join(".git").exists() {
        Some("it is another repository")
    } else {
        None
    }
}
