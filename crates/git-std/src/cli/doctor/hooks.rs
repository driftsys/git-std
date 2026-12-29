use std::path::Path;

use standard_githooks::KNOWN_HOOKS;

use super::{Hint, HookEntry, hook_scripts};
use crate::cli::hook::{HookScript, LIFECYCLE_HOOKS};

// ── Hooks section ─────────────────────────────────────────────────────────────

fn has_lfs_in_gitattributes(root: &Path) -> bool {
    crate::cli::lfs::has_declarations(root).unwrap_or(false)
}

pub(super) fn build_hooks_section(root: &Path) -> (Vec<HookEntry>, Vec<Hint>) {
    let hooks_dir = root.join(".githooks");
    let mut hints = Vec::new();
    if has_lfs_in_gitattributes(root) {
        match crate::cli::lfs::upload_state(root) {
            crate::cli::lfs::UploadState::Managed => {}
            crate::cli::lfs::UploadState::Custom => hints.push(Hint(
                "custom pre-push hook: LFS upload integration is unverified".to_owned(),
            )),
            crate::cli::lfs::UploadState::Missing => hints.push(Hint(
                "LFS uploads are not enabled — run 'git std lfs install'".to_owned(),
            )),
        }
    }

    // Health checks — only emit hints when something is wrong.
    if !hooks_dir.exists() {
        hints.push(Hint(".githooks/ not found — run 'git std init'".to_owned()));
    } else {
        // Check core.hooksPath is set to .githooks/
        let hooks_path = std::process::Command::new("git")
            .current_dir(root)
            .args(["config", "core.hooksPath"])
            .output()
            .ok()
            .and_then(|o| {
                if o.status.success() {
                    Some(String::from_utf8_lossy(&o.stdout).trim().to_owned())
                } else {
                    None
                }
            });
        match hooks_path.as_deref() {
            Some(".githooks") => {}
            Some(other) => hints.push(Hint(format!(
                "core.hooksPath is '{other}', expected '.githooks' — run 'git std bootstrap'"
            ))),
            None => hints.push(Hint(
                "core.hooksPath not configured — run 'git std bootstrap'".to_owned(),
            )),
        }

        hints.extend(hook_scripts::hints(&hooks_dir).into_iter().map(Hint));
    }

    // Build hook entries from all known git hooks + lifecycle hooks.
    let all_hooks: Vec<&str> = KNOWN_HOOKS
        .iter()
        .copied()
        .chain(LIFECYCLE_HOOKS.iter().copied())
        .collect();

    let entries = all_hooks
        .iter()
        .filter_map(|hook_name| {
            // Skip hooks with no .hooks file.
            let content = read_hook_file(&hooks_dir, hook_name, &mut hints)?;
            let is_lifecycle = LIFECYCLE_HOOKS.contains(hook_name);
            // A bump runs their lines without a glob filter.
            let commands = if is_lifecycle {
                standard_githooks::parse_unfiltered(&content)
            } else {
                standard_githooks::parse(&content)
            };
            let (enabled, label) = if is_lifecycle {
                (true, "enabled")
            } else {
                let active = HookScript::read(&hooks_dir.join(hook_name), hook_name);
                (active.is_enabled(), active.label())
            };
            Some(HookEntry {
                name: hook_name,
                enabled,
                label,
                commands,
            })
        })
        .collect();
    // Not a listed hook, but `git std bootstrap` runs its commands.
    read_hook_file(&hooks_dir, "bootstrap", &mut hints);

    (entries, hints)
}

/// The content of the `.hooks` file of `name`, or `None` if there is no such file and
/// no hook file runs it. A file that cannot be read gives a hint and counts as empty.
fn read_hook_file(hooks_dir: &Path, name: &str, hints: &mut Vec<Hint>) -> Option<String> {
    let path = hooks_dir.join(format!("{name}.hooks"));
    let error = match std::fs::read_to_string(&path) {
        Ok(content) => return Some(content),
        Err(error) => error,
    };
    // A script of the user can have the name of a hook and needs no `.hooks` file. Git
    // never starts a file with the name of the bootstrap hook or of a bump hook.
    let is_needed =
        KNOWN_HOOKS.contains(&name) && HookScript::read(&hooks_dir.join(name), name).calls_runner();
    let is_missing = error.kind() == std::io::ErrorKind::NotFound && !path.is_symlink();
    if is_missing && !is_needed {
        return None;
    }
    let remedy = if is_missing {
        " \u{2014} create the file; it can be empty"
    } else {
        ""
    };
    hints.push(Hint(format!(
        "cannot read .githooks/{name}.hooks: {error}{remedy}"
    )));
    Some(String::new())
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_hooks_section_shows_only_hooks_with_files() {
        let dir = tempfile::tempdir().unwrap();
        let hooks_dir = dir.path().join(".githooks");
        std::fs::create_dir_all(&hooks_dir).unwrap();
        std::fs::write(hooks_dir.join("pre-commit.hooks"), "! cargo fmt --check\n").unwrap();

        let (entries, _hints) = build_hooks_section(dir.path());
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "pre-commit");
        assert_eq!(entries[0].commands.len(), 1);
    }

    #[test]
    fn build_hooks_section_disabled_when_no_shim() {
        let dir = tempfile::tempdir().unwrap();
        let hooks_dir = dir.path().join(".githooks");
        std::fs::create_dir_all(&hooks_dir).unwrap();
        std::fs::write(hooks_dir.join("pre-commit.hooks"), "! cargo fmt\n").unwrap();
        // No shim file → disabled

        let (entries, _hints) = build_hooks_section(dir.path());
        assert!(!entries[0].enabled);
    }

    #[test]
    fn build_hooks_section_enabled_when_shim_exists() {
        let dir = tempfile::tempdir().unwrap();
        let hooks_dir = dir.path().join(".githooks");
        std::fs::create_dir_all(&hooks_dir).unwrap();
        std::fs::write(hooks_dir.join("pre-commit.hooks"), "! cargo fmt\n").unwrap();
        let shim = hooks_dir.join("pre-commit");
        std::fs::write(&shim, standard_githooks::generate_shim("pre-commit")).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(shim, std::fs::Permissions::from_mode(0o755)).unwrap();
        }

        let (entries, _hints) = build_hooks_section(dir.path());
        assert!(entries[0].enabled);
    }
}
