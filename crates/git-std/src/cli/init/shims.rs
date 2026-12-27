//! Shims for `git std init`: one file for each Git hook, active or `.off`.
//!
//! A file with another command belongs to the user. Only `--force` replaces it. A
//! shim with other comments or another `#!` line is still a shim.

use std::path::Path;

use standard_githooks::{KNOWN_HOOKS, generate_shim};
use yansi::Paint;

use super::{make_executable, write_content};
use crate::cli::hook::{HookScript, ScriptKind};
use crate::ui;

/// Write an active shim for each hook in `selected`, and an `.off` shim for each
/// other hook. A hook with a script of the user stays as it is without `force`.
///
/// Adds each file that it changes or removes to `changed`. An error is reported.
pub fn write_shims(
    root: &Path,
    selected: &[&str],
    force: bool,
    changed: &mut Vec<String>,
) -> Result<(), ()> {
    for hook_name in KNOWN_HOOKS {
        let active = format!(".githooks/{hook_name}");
        let off = format!("{active}.off");
        let is_custom = |name: &str| HookScript::read(&root.join(name), hook_name).is_custom();
        let (is_custom_active, is_custom_off) = (is_custom(&active), is_custom(&off));

        if (is_custom_active || is_custom_off) && !force {
            let (scripts, reason) = match (is_custom_active, is_custom_off) {
                (true, true) => (format!("{active} and {off}"), "are not git-std shims"),
                (true, false) => (active, "is not a git-std shim"),
                _ => (off, "is not a git-std shim"),
            };
            ui::warning(&format!(
                "{scripts} {reason}: the {hook_name} hook stays as it is \
                 (to use the shim, rename or delete {scripts} and run 'git std init' again)"
            ));
            continue;
        }

        let is_enabled = selected.contains(hook_name);
        let (shim, stale) = if is_enabled {
            (&active, &off)
        } else {
            (&off, &active)
        };
        // Remove a script instead of writing into it: it can be a link.
        for (name, is_custom) in [(&active, is_custom_active), (&off, is_custom_off)] {
            let is_stale = name == stale && root.join(name).symlink_metadata().is_ok();
            if !is_custom && !is_stale {
                continue;
            }
            if let Err(e) = std::fs::remove_file(root.join(name)) {
                ui::error(&format!("cannot remove {name}: {e}"));
                return Err(());
            }
            changed.push(name.clone());
            if is_custom {
                ui::warning(&format!("replaced {name}, which was not a git-std shim"));
            }
        }
        if let Err(e) = write_content(root, shim, &generate_shim(hook_name), changed) {
            ui::error(&format!("cannot write {shim}: {e}"));
            return Err(());
        }
        make_executable(root, shim, changed)?;
        // The user can have renamed the shim. Then the old name is still in the index.
        if changed.contains(shim) {
            changed.push(stale.clone());
        }

        let status_label = if is_enabled {
            "enabled ".green().to_string()
        } else {
            "disabled".dim().to_string()
        };
        ui::info(&format!("{}  {hook_name:<22} {status_label}", ui::pass()));
    }
    warn_about_unreadable_hooks(root);
    Ok(())
}

/// Name the `.hooks` file of each active shim that `git std hook run` cannot read.
fn warn_about_unreadable_hooks(root: &Path) {
    for hook_name in KNOWN_HOOKS {
        let active = HookScript::read(&root.join(".githooks").join(hook_name), hook_name);
        if active.kind == ScriptKind::Missing || active.is_custom() {
            continue;
        }
        let commands = format!(".githooks/{hook_name}.hooks");
        if let Err(e) = std::fs::read_to_string(root.join(&commands)) {
            ui::warning(&format!(
                "cannot read {commands}: {e}: the {hook_name} hook fails until this file can be read"
            ));
        }
    }
}
