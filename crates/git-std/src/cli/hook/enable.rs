use std::path::Path;

use standard_githooks::{KNOWN_HOOKS, repair_shim};

use super::{HookScript, LIFECYCLE_HOOKS, ScriptKind};
use crate::ui;

/// Return `true` when `hook_name` has a shim that can be enabled or disabled.
/// Otherwise report why it has none.
fn check_has_shim(hook_name: &str) -> bool {
    if KNOWN_HOOKS.contains(&hook_name) {
        return true;
    }
    let message = if LIFECYCLE_HOOKS.contains(&hook_name) {
        format!(
            "{hook_name} has no shim to enable or disable: git std bump runs it when \
             .githooks/{hook_name}.hooks exists"
        )
    } else if hook_name == "bootstrap" {
        "bootstrap has no shim to enable or disable: git std bootstrap runs it when \
         .githooks/bootstrap.hooks exists"
            .to_string()
    } else {
        format!(
            "unknown hook '{hook_name}' — known hooks: {}",
            KNOWN_HOOKS.join(", ")
        )
    };
    ui::error(&message);
    false
}

/// Report that `command` must not change the file `name`, and return the exit code.
fn refuse(command: &str, hook_name: &str, name: &str) -> i32 {
    ui::error(&format!(
        "cannot {command} {hook_name}: .githooks/{name} is not a git-std shim \
         \u{2014} 'git std hook {command}' changes only shims"
    ));
    1
}

/// Run the `hook enable <hook>` subcommand. Returns the process exit code.
pub fn enable(hook_name: &str) -> i32 {
    if !check_has_shim(hook_name) {
        return 1;
    }

    let hooks_dir = match super::hooks_dir() {
        Ok(d) => d,
        Err(code) => return code,
    };
    let active_path = hooks_dir.join(hook_name);
    let off_name = format!("{hook_name}.off");
    let off_path = hooks_dir.join(&off_name);

    let active = HookScript::read(&active_path, hook_name);
    if active.is_custom() {
        return refuse("enable", hook_name, hook_name);
    }
    let is_disabled = active.kind == ScriptKind::Missing;
    if is_disabled {
        let off = HookScript::read(&off_path, hook_name);
        if off.kind == ScriptKind::Missing {
            ui::error(&format!("{off_name} not found — run 'git std init' first"));
            return 1;
        }
        if off.is_custom() {
            // Only the user can decide that this script is the hook.
            ui::error(&format!(
                "cannot enable {hook_name}: .githooks/{off_name} is not a git-std shim \
                 \u{2014} 'git std hook enable' changes only shims; to use it as the hook, \
                 rename it to .githooks/{hook_name}"
            ));
            return 1;
        }
    }

    // The new name comes last: a shim that cannot be repaired stays disabled.
    let result = if is_disabled {
        repair(&off_path, hook_name).and_then(|_| {
            std::fs::rename(&off_path, &active_path)?;
            Ok(true)
        })
    } else {
        repair(&active_path, hook_name)
    };
    match result {
        Ok(true) => {
            ui::info(&format!("{}  {hook_name} enabled", ui::pass()));
            0
        }
        Ok(false) => {
            ui::info(&format!("{} {hook_name} is already enabled", ui::warn()));
            0
        }
        Err(e) => {
            ui::error(&format!("cannot enable {hook_name}: {e}"));
            1
        }
    }
}

/// Correct the command, the line ends and the execute permission of the shim `path`. Returns
/// whether something changed.
pub(crate) fn repair(path: &Path, hook_name: &str) -> std::io::Result<bool> {
    let text = std::fs::read_to_string(path)?;
    let repaired = repair_shim(&text, hook_name);
    let has_other_text = repaired != text;
    if has_other_text {
        // Without truncation first: a write that fails must not leave an empty hook.
        let mut file = std::fs::OpenOptions::new().write(true).open(path)?;
        std::io::Write::write_all(&mut file, repaired.as_bytes())?;
        file.set_len(repaired.len() as u64)?;
    }
    let lacks_permission = HookScript::read(path, hook_name).lacks_permission;
    #[cfg(unix)]
    if lacks_permission {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))?;
    }
    Ok(has_other_text || lacks_permission)
}

/// Run the `hook disable <hook>` subcommand. Returns the process exit code.
pub fn disable(hook_name: &str) -> i32 {
    if !check_has_shim(hook_name) {
        return 1;
    }

    let hooks_dir = match super::hooks_dir() {
        Ok(d) => d,
        Err(code) => return code,
    };
    let active_path = hooks_dir.join(hook_name);
    let off_name = format!("{hook_name}.off");
    let off_path = hooks_dir.join(&off_name);

    let active = HookScript::read(&active_path, hook_name);
    let off = HookScript::read(&off_path, hook_name);
    if active.is_custom() {
        return refuse("disable", hook_name, hook_name);
    }
    if active.kind == ScriptKind::Missing {
        if off.kind == ScriptKind::Missing {
            ui::error(&format!("{hook_name} not found — run 'git std init' first"));
            return 1;
        }
        ui::info(&format!("{} {hook_name} is already disabled", ui::warn()));
        return 0;
    }
    if off.is_custom() {
        return refuse("disable", hook_name, &off_name);
    }

    if let Err(e) = std::fs::rename(&active_path, &off_path) {
        ui::error(&format!("cannot disable {hook_name}: {e}"));
        return 1;
    }

    ui::info(&format!("{}  {hook_name} disabled", ui::pass()));
    0
}
