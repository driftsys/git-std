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
    // A rename of one hard link to another link of the same file does nothing and
    // reports no error. The active name is removed only if the `.off` name is proved to
    // keep the content: another process can rename the `.off` file back in between.
    if active_path.symlink_metadata().is_ok() {
        if !is_same_file(&active_path, &off_path) {
            ui::error(&format!(
                "cannot disable {hook_name}: .githooks/{hook_name} still exists"
            ));
            return 1;
        }
        if let Err(e) = std::fs::remove_file(&active_path) {
            ui::error(&format!(
                "cannot disable {hook_name}: cannot remove .githooks/{hook_name}: {e}"
            ));
            return 1;
        }
    }

    ui::info(&format!("{}  {hook_name} disabled", ui::pass()));
    0
}

/// Whether both names exist and are hard links to one file. The answer is always `false`
/// on a platform where the standard library cannot compare the two.
#[cfg(unix)]
fn is_same_file(first: &Path, second: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (first.symlink_metadata(), second.symlink_metadata()) {
        (Ok(first), Ok(second)) => first.dev() == second.dev() && first.ino() == second.ino(),
        _ => false,
    }
}

#[cfg(not(unix))]
fn is_same_file(_first: &Path, _second: &Path) -> bool {
    false
}

#[cfg(all(test, unix))]
mod tests {
    use super::is_same_file;

    #[test]
    fn only_two_hard_links_to_one_file_are_the_same_file() {
        let dir = tempfile::tempdir().unwrap();
        let name = |name: &str| dir.path().join(name);
        std::fs::write(name("pre-commit"), "text").unwrap();
        std::fs::hard_link(name("pre-commit"), name("link")).unwrap();
        std::fs::write(name("copy"), "text").unwrap();

        assert!(is_same_file(&name("pre-commit"), &name("link")));
        assert!(!is_same_file(&name("pre-commit"), &name("copy")));
        assert!(!is_same_file(&name("pre-commit"), &name("missing")));
        assert!(!is_same_file(&name("missing"), &name("pre-commit")));
    }
}
