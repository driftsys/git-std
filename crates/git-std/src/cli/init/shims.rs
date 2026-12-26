//! Shims for `git std init`: one file for each Git hook, active or `.off`.
//!
//! A file that git-std did not generate belongs to the user. Only `--force`
//! replaces it.

use std::path::Path;

use standard_githooks::{KNOWN_HOOKS, generate_shim};
use yansi::Paint;

use crate::ui;

/// Write an active shim for each hook in `selected`, and an `.off` shim for each
/// other hook. A hook with a script of the user stays as it is without `force`.
///
/// Adds each file that it writes or removes to `changed`. An error is reported.
pub fn write_shims(
    root: &Path,
    selected: &[&str],
    force: bool,
    changed: &mut Vec<String>,
) -> Result<(), ()> {
    for hook_name in KNOWN_HOOKS {
        let active = format!(".githooks/{hook_name}");
        let off = format!("{active}.off");
        let is_custom = |name: &str| is_custom(&root.join(name), hook_name);
        let (custom_active, custom_off) = (is_custom(&active), is_custom(&off));

        if (custom_active || custom_off) && !force {
            let scripts = match (custom_active, custom_off) {
                (true, true) => format!("{active} and {off} are not git-std shims"),
                (true, false) => format!("{active} is not a git-std shim"),
                _ => format!("{off} is not a git-std shim"),
            };
            ui::warning(&format!(
                "{scripts}: the {hook_name} hook stays as it is (use --force to write the shim)"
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
        for (name, is_custom) in [(&active, custom_active), (&off, custom_off)] {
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
        write_shim(root, shim, hook_name, changed)?;

        let status_label = if is_enabled {
            "enabled ".green().to_string()
        } else {
            "disabled".dim().to_string()
        };
        ui::info(&format!("{}  {hook_name:<22} {status_label}", ui::pass()));
    }
    Ok(())
}

fn write_shim(
    root: &Path,
    name: &str,
    hook_name: &str,
    changed: &mut Vec<String>,
) -> Result<(), ()> {
    let path = root.join(name);
    if let Err(e) = std::fs::write(&path, generate_shim(hook_name)) {
        ui::error(&format!("cannot write {name}: {e}"));
        return Err(());
    }
    changed.push(name.to_owned());
    super::make_executable(&path, name)
}

/// Whether `path` exists and is not a shim that git-std generated.
fn is_custom(path: &Path, hook_name: &str) -> bool {
    match path.symlink_metadata() {
        Ok(metadata) if metadata.is_file() => {
            !std::fs::read_to_string(path).is_ok_and(|text| is_shim(&text, hook_name))
        }
        // A link, also one to a shim or without a target.
        Ok(_) => true,
        Err(_) => false,
    }
}

/// Whether `text` is a shim of any version of git-std: its only command is the one
/// that runs the hook. The first versions had `hooks run` and no comment. A command
/// that differs in any way belongs to the user.
fn is_shim(text: &str, hook_name: &str) -> bool {
    let mut commands = text
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.trim_start().starts_with('#'));
    let is_generated = |line: &str| {
        line == format!("exec git std hook run {hook_name} -- \"$@\"")
            || line == format!("exec git std hooks run {hook_name} -- \"$@\"")
    };
    commands.next().is_some_and(is_generated) && commands.next().is_none()
}
