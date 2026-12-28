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
        Ok(true) => ui::info(&format!("{}  {hook_name} enabled", ui::pass())),
        Ok(false) => ui::info(&format!("{} {hook_name} is already enabled", ui::warn())),
        Err(e) => {
            ui::error(&format!("cannot enable {hook_name}: {e}"));
            return 1;
        }
    }
    super::warn_if_unreadable(&hooks_dir, hook_name);
    0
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

    let active = disable_kind(&active_path, HookScript::read(&active_path, hook_name));
    let off = HookScript::read(&off_path, hook_name);
    if matches!(active, ScriptKind::Custom { .. }) {
        return refuse("disable", hook_name, hook_name);
    }
    if active == ScriptKind::Missing {
        if off.kind == ScriptKind::Missing {
            ui::error(&format!("{hook_name} not found — run 'git std init' first"));
            return 1;
        }
        ui::info(&already_disabled(hook_name));
        return 0;
    }
    if off.is_custom() {
        return refuse("disable", hook_name, &off_name);
    }

    match rename_to_off(&active_path, &off_path, hook_name) {
        Ok(message) => {
            ui::info(&message);
            0
        }
        Err(message) => {
            ui::error(&message);
            1
        }
    }
}

// Another process can rename the shim between the metadata and content reads.
// Check the name itself so that a link without a target stays custom.
fn disable_kind(path: &Path, script: HookScript) -> ScriptKind {
    if script.is_custom()
        && matches!(path.symlink_metadata(), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
    {
        return ScriptKind::Missing;
    }
    script.kind
}

fn already_disabled(hook_name: &str) -> String {
    format!("{} {hook_name} is already disabled", ui::warn())
}

fn rename_to_off(active_path: &Path, off_path: &Path, hook_name: &str) -> Result<String, String> {
    if let Err(e) = std::fs::rename(active_path, off_path) {
        use std::io::ErrorKind::NotFound;
        if e.kind() == NotFound
            && matches!(active_path.symlink_metadata(), Err(error) if error.kind() == NotFound)
            && off_path.symlink_metadata().is_ok()
        {
            return Ok(already_disabled(hook_name));
        }
        return Err(format!("cannot disable {hook_name}: {e}"));
    }
    remove_remaining_name(active_path, off_path, hook_name)?;
    Ok(format!("{}  {hook_name} disabled", ui::pass()))
}

/// Remove the active name if it is still there after the rename to the `.off` name.
/// Returns the message of the failure.
///
/// A rename of one hard link to another link of the same file does nothing and reports
/// no error. The active name is removed only if both names are the same file at this
/// check, so the `.off` name has the content. Another process that writes in the
/// directory at the same time can still remove the `.off` name after the check.
fn remove_remaining_name(
    active_path: &Path,
    off_path: &Path,
    hook_name: &str,
) -> Result<(), String> {
    use std::io::ErrorKind::NotFound;
    match active_path.symlink_metadata() {
        Ok(_) => {}
        Err(e) if e.kind() == NotFound => return Ok(()),
        Err(e) => {
            return Err(format!(
                "cannot disable {hook_name}: cannot read .githooks/{hook_name}: {e}"
            ));
        }
    }
    if !is_same_file(active_path, off_path) {
        // Another process removed the name after the first check: the hook is disabled.
        if matches!(active_path.symlink_metadata(), Err(e) if e.kind() == NotFound) {
            return Ok(());
        }
        return Err(format!(
            "cannot disable {hook_name}: .githooks/{hook_name} still exists"
        ));
    }
    match std::fs::remove_file(active_path) {
        Ok(()) => Ok(()),
        // Another process removed the name: the hook is disabled.
        Err(e) if e.kind() == NotFound => Ok(()),
        Err(e) => Err(format!(
            "cannot disable {hook_name}: cannot remove .githooks/{hook_name}: {e}"
        )),
    }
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

#[cfg(test)]
mod tests {
    use super::remove_remaining_name;

    #[test]
    fn disable_rechecks_a_name_that_disappeared_during_inspection() {
        use super::{HookScript, ScriptKind, disable_kind};

        let dir = tempfile::tempdir().unwrap();
        let active = dir.path().join("pre-commit");
        std::fs::write(&active, "custom").unwrap();
        let script = HookScript::read(&active, "pre-commit");
        assert!(script.is_custom());
        assert_eq!(disable_kind(&active, script), script.kind);

        std::fs::rename(&active, active.with_extension("off")).unwrap();
        assert_eq!(disable_kind(&active, script), ScriptKind::Missing);

        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("missing", &active).unwrap();
            assert_eq!(disable_kind(&active, script), script.kind);
        }
    }

    #[test]
    fn concurrent_disable_requires_the_disabled_name() {
        let dir = tempfile::tempdir().unwrap();
        let active = dir.path().join("pre-commit");
        let off = dir.path().join("pre-commit.off");
        let error = super::rename_to_off(&active, &off, "pre-commit").unwrap_err();
        assert!(error.starts_with("cannot disable pre-commit:"), "{error}");
        std::fs::write(&off, "shim").unwrap();
        let message = super::rename_to_off(&active, &off, "pre-commit").unwrap();
        assert!(
            message.ends_with("pre-commit is already disabled"),
            "{message:?}"
        );
        assert_eq!(std::fs::read_to_string(off).unwrap(), "shim");
    }

    const STILL_EXISTS: &str = "cannot disable pre-commit: .githooks/pre-commit still exists";

    #[cfg(unix)]
    #[test]
    fn only_two_hard_links_to_one_file_are_the_same_file() {
        use super::is_same_file;

        let dir = tempfile::tempdir().unwrap();
        let name = |name: &str| dir.path().join(name);
        std::fs::write(name("pre-commit"), "text").unwrap();
        std::fs::hard_link(name("pre-commit"), name("link")).unwrap();
        std::fs::write(name("copy"), "text").unwrap();
        std::os::unix::fs::symlink("pre-commit", name("symbolic")).unwrap();

        assert!(is_same_file(&name("pre-commit"), &name("link")));
        assert!(!is_same_file(&name("pre-commit"), &name("copy")));
        assert!(!is_same_file(&name("pre-commit"), &name("symbolic")));
        assert!(!is_same_file(&name("symbolic"), &name("pre-commit")));
        assert!(!is_same_file(&name("pre-commit"), &name("missing")));
        assert!(!is_same_file(&name("missing"), &name("pre-commit")));
    }

    #[cfg(unix)]
    #[test]
    fn an_active_name_that_cannot_be_read_is_a_failure() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("file"), "").unwrap();
        // A name below a regular file gives an error that is not "not found".
        let active = dir.path().join("file/pre-commit");
        let result = remove_remaining_name(&active, &dir.path().join("off"), "pre-commit");
        assert!(
            result
                .unwrap_err()
                .starts_with("cannot disable pre-commit: cannot read .githooks/pre-commit: ")
        );
    }

    #[test]
    fn an_active_name_that_is_gone_is_no_failure() {
        let dir = tempfile::tempdir().unwrap();
        let (active, off) = (
            dir.path().join("pre-commit"),
            dir.path().join("pre-commit.off"),
        );
        std::fs::write(&off, "shim").unwrap();

        assert_eq!(remove_remaining_name(&active, &off, "pre-commit"), Ok(()));
        assert_eq!(std::fs::read_to_string(&off).unwrap(), "shim");
    }

    /// The `.off` name does not have the content, so the active name must stay.
    #[test]
    fn an_active_name_that_is_another_file_stays() {
        for off_text in [Some("shim"), None] {
            let dir = tempfile::tempdir().unwrap();
            let (active, off) = (
                dir.path().join("pre-commit"),
                dir.path().join("pre-commit.off"),
            );
            std::fs::write(&active, "shim").unwrap();
            if let Some(text) = off_text {
                std::fs::write(&off, text).unwrap();
            }

            let result = remove_remaining_name(&active, &off, "pre-commit");

            assert_eq!(result, Err(STILL_EXISTS.to_owned()), "{off_text:?}");
            assert_eq!(std::fs::read_to_string(&active).unwrap(), "shim");
            assert_eq!(off.exists(), off_text.is_some());
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_active_name_of_two_hard_links_is_removed() {
        let dir = tempfile::tempdir().unwrap();
        let (active, off) = (
            dir.path().join("pre-commit"),
            dir.path().join("pre-commit.off"),
        );
        std::fs::write(&active, "shim").unwrap();
        std::fs::hard_link(&active, &off).unwrap();

        assert_eq!(remove_remaining_name(&active, &off, "pre-commit"), Ok(()));
        assert!(active.symlink_metadata().is_err());
        assert_eq!(std::fs::read_to_string(&off).unwrap(), "shim");
    }
}
