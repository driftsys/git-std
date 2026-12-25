use standard_githooks::KNOWN_HOOKS;

use super::LIFECYCLE_HOOKS;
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
    let off_path = hooks_dir.join(format!("{hook_name}.off"));

    if active_path.exists() {
        ui::info(&format!("{} {hook_name} is already enabled", ui::warn()));
        return 0;
    }

    if !off_path.exists() {
        ui::error(&format!(
            "{hook_name}.off not found — run 'git std init' first"
        ));
        return 1;
    }

    if let Err(e) = std::fs::rename(&off_path, &active_path) {
        ui::error(&format!("cannot enable {hook_name}: {e}"));
        return 1;
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let perms = std::fs::Permissions::from_mode(0o755);
        let _ = std::fs::set_permissions(&active_path, perms);
    }

    ui::info(&format!("{}  {hook_name} enabled", ui::pass()));
    0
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
    let off_path = hooks_dir.join(format!("{hook_name}.off"));

    if off_path.exists() {
        ui::info(&format!("{} {hook_name} is already disabled", ui::warn()));
        return 0;
    }

    if !active_path.exists() {
        ui::error(&format!("{hook_name} not found — run 'git std init' first"));
        return 1;
    }

    if let Err(e) = std::fs::rename(&active_path, &off_path) {
        ui::error(&format!("cannot disable {hook_name}: {e}"));
        return 1;
    }

    ui::info(&format!("{}  {hook_name} disabled", ui::pass()));
    0
}
