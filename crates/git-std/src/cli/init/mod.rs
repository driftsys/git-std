//! `git std init` — single maintainer setup command.
//!
//! Sets up the hooks, the bootstrap script and the configuration.
//! Steps:
//! 1. Create `.githooks/` directory.
//! 2. Set `core.hooksPath` to `.githooks`.
//! 3. Write `.hooks` templates (pre-commit, commit-msg, pre-push).
//! 4. Prompt which hooks to enable, write shims. A script that is not a shim
//!    stays, except with `--force`.
//! 5. Generate `./bootstrap` script.
//! 6. Generate `.githooks/bootstrap.hooks`.
//! 7. Create `.git-std.toml` with taplo schema directive. An existing file
//!    stays as it is, except with `--force`, which replaces it. One that cannot
//!    be read stops `init`, except with `--force`.
//! 8. Append post-clone section to README/AGENTS (if found).
//! 9. Stage the files that this run changed, an untracked `.git-std.toml`, and
//!    the untracked `.hooks` file of each active shim that is staged, without
//!    the files that Git ignores. This runs also if one of the steps 3 to 8
//!    fails.
//!
//! No step writes a file through a link. `--force` replaces the link itself, but
//! README.md, AGENTS.md and the directory `.githooks` stay links.

mod bootstrap;
mod scaffold;
mod shims;
#[cfg(test)]
mod skill_guards;
mod stage;

use std::io::IsTerminal;
use std::path::Path;
use std::process::Command;

use inquire::MultiSelect;

use standard_githooks::{KNOWN_HOOKS, generate_hooks_template};

use super::hook::LIFECYCLE_HOOKS;
use crate::ui;

use bootstrap::{append_bootstrap_marker, write_bootstrap_hooks, write_bootstrap_script};
use scaffold::{generate_lifecycle_hook_template, is_config_readable, write_config_file};
use shims::write_shims;
use stage::stage;

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

const BOOTSTRAP_HOOKS_FILE: &str = ".githooks/bootstrap.hooks";
const PRE_PUSH_HOOKS_FILE: &str = ".githooks/pre-push.hooks";
const BOOTSTRAP_SCRIPT: &str = "bootstrap";
const CONFIG_FILE: &str = ".git-std.toml";
const MARKER: &str = "<!-- git-std:bootstrap -->";

// ---------------------------------------------------------------------------
// Shared types
// ---------------------------------------------------------------------------

enum FileResult {
    Created,
    Skipped,
    Error,
}

/// Write the file `name` in `root`. An existing file or link stays without `force`.
/// With `force`, a link is replaced, and its target is never written.
fn write_file(
    root: &Path,
    name: &str,
    content: &str,
    force: bool,
    changed: &mut Vec<String>,
) -> FileResult {
    let path = root.join(name);
    if path.symlink_metadata().is_ok() && !force {
        return FileResult::Skipped;
    }
    let is_link = path.is_symlink();
    let removed = if is_link {
        std::fs::remove_file(&path)
    } else {
        Ok(())
    };
    if let Err(e) = removed.and_then(|()| write_content(root, name, content, changed)) {
        ui::error(&format!("cannot write {name}: {e}"));
        return FileResult::Error;
    }
    if is_link {
        ui::warning(&format!("replaced {name}, which was a link"));
    }
    FileResult::Created
}

/// Write `content` to the file `name`, which is not a link, and add the name to
/// `changed`. A file that has this content stays as it is.
fn write_content(
    root: &Path,
    name: &str,
    content: &str,
    changed: &mut Vec<String>,
) -> std::io::Result<()> {
    let path = root.join(name);
    if !std::fs::read(&path).is_ok_and(|text| text == content.as_bytes()) {
        std::fs::write(&path, content)?;
        changed.push(name.to_owned());
    }
    Ok(())
}

/// Make the generated script `name` executable, and add its name to `changed` if it
/// was not. An error is reported.
#[cfg(unix)]
fn make_executable(root: &Path, name: &str, changed: &mut Vec<String>) -> Result<(), ()> {
    use std::os::unix::fs::PermissionsExt;
    let path = root.join(name);
    let mut set_mode = || {
        // Git records only the permission of the owner.
        if path.metadata()?.permissions().mode() & 0o100 == 0 {
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))?;
            changed.push(name.to_owned());
        }
        Ok(())
    };
    set_mode().map_err(|e: std::io::Error| {
        ui::error(&format!("cannot set permissions on {name}: {e}"));
    })
}

#[cfg(not(unix))]
fn make_executable(_root: &Path, _name: &str, _changed: &mut Vec<String>) -> Result<(), ()> {
    Ok(())
}

/// Resolve which hooks to enable for `git std init`.
///
/// Honours the `GIT_STD_HOOKS_ENABLE` escape hatch (`all`, `none`, or a
/// comma-separated list); otherwise prompts interactively. Returns `Err(1)`
/// when there is no TTY and the env override is unset, or when the user
/// cancels the prompt. Callers must resolve the selection *before* mutating
/// any repository state so a non-interactive failure leaves nothing behind
/// (#504).
fn resolve_enabled_hooks() -> Result<Vec<&'static str>, i32> {
    let default_enabled = ["pre-commit", "commit-msg"];

    // Test/CI escape hatch — not a supported public API.
    // Accepts "all", "none", or a comma-separated list of hook names.
    if let Ok(val) = std::env::var("GIT_STD_HOOKS_ENABLE") {
        let selected = match val.to_lowercase().as_str() {
            "all" => KNOWN_HOOKS.to_vec(),
            "none" => vec![],
            _ => val
                .split(',')
                .map(|s| s.trim())
                .filter_map(|s| KNOWN_HOOKS.iter().find(|h| **h == s).copied())
                .collect(),
        };
        return Ok(selected);
    }

    if !std::io::stdin().is_terminal() {
        ui::error("interactive prompt requires a TTY");
        ui::hint("set GIT_STD_HOOKS_ENABLE to select hooks non-interactively");
        ui::hint("  GIT_STD_HOOKS_ENABLE=all            enable all hooks");
        ui::hint("  GIT_STD_HOOKS_ENABLE=pre-commit     comma-separated list");
        ui::hint("  GIT_STD_HOOKS_ENABLE=none            skip all hooks");
        return Err(1);
    }

    let options: Vec<&str> = KNOWN_HOOKS.to_vec();
    match MultiSelect::new("Which hooks do you want to enable?", options)
        .with_default(
            &KNOWN_HOOKS
                .iter()
                .enumerate()
                .filter(|(_, h)| default_enabled.contains(h))
                .map(|(i, _)| i)
                .collect::<Vec<_>>(),
        )
        .prompt()
    {
        Ok(s) => Ok(s),
        Err(_) => {
            ui::error("init cancelled");
            Err(1)
        }
    }
}

// ---------------------------------------------------------------------------
// Public entry point
// ---------------------------------------------------------------------------

/// Run `git std init`. Returns the process exit code.
///
/// When `refresh` is true, only creates a missing `.git-std.toml` — skips hook
/// setup, bootstrap, and README markers.
pub fn run(force: bool, refresh: bool) -> i32 {
    let cwd = std::env::current_dir().unwrap_or_default();
    let root = match crate::git::workdir(&cwd) {
        Ok(r) => r,
        Err(_) => {
            ui::error("not inside a git repository");
            return 1;
        }
    };

    // `--force` replaces the file, but `--refresh` never does.
    if (refresh || !force) && !is_config_readable(&root) {
        return 1;
    }

    // The files to stage.
    let mut changed: Vec<String> = Vec::new();

    if refresh {
        match write_config_file(&root, false, &mut changed) {
            FileResult::Created => {
                ui::info(&format!("{}  {CONFIG_FILE} created", ui::pass()));
                if stage(&root, &changed).is_err() {
                    return 1;
                }
            }
            FileResult::Skipped => {
                ui::info(&format!("{}  {CONFIG_FILE} unchanged", ui::pass()));
            }
            FileResult::Error => return 1,
        }
        return 0;
    }

    let hooks_dir = root.join(".githooks");

    // Resolve which hooks to enable *before* touching the repository, so a
    // non-interactive run without a TTY fails cleanly with no partial state
    // (#504).
    let selected = match resolve_enabled_hooks() {
        Ok(s) => s,
        Err(code) => return code,
    };
    let has_lfs = match super::lfs::has_declarations(&root) {
        Ok(has_lfs) => has_lfs,
        Err(error) => {
            ui::error(&format!("cannot inspect LFS rules: {error}"));
            return 1;
        }
    };
    let install_lfs = if has_lfs && std::io::stdin().is_terminal() {
        match inquire::Confirm::new("Configure Git LFS for this repository?")
            .with_default(false)
            .prompt()
        {
            Ok(install) => install,
            Err(_) => {
                ui::error("init cancelled");
                return 1;
            }
        }
    } else {
        false
    };

    if install_lfs && !super::lfs::is_available(&root) {
        ui::error("git-lfs is required but not installed");
        ui::hint("install Git LFS, then retry 'git std init'");
        return 1;
    }

    // The LFS setup adds a line to this file and must not write through a link.
    if install_lfs && !force && root.join(PRE_PUSH_HOOKS_FILE).is_symlink() {
        ui::error(&format!(
            "cannot configure Git LFS: {PRE_PUSH_HOOKS_FILE} is a link"
        ));
        ui::hint("replace the link with a regular file, or do not configure Git LFS");
        return 1;
    }

    // ── Step 1: ensure .githooks/ exists ────────────────────────────────────
    if let Err(e) = std::fs::create_dir_all(&hooks_dir) {
        ui::error(&format!("cannot create .githooks/: {e}"));
        return 1;
    }

    // ── Step 2: set core.hooksPath ───────────────────────────────────────────
    let status = Command::new("git")
        .args(["config", "core.hooksPath", ".githooks"])
        .status();

    match status {
        Ok(s) if s.success() => {
            ui::info(&format!("{}  git hooks configured", ui::pass()));
        }
        _ => {
            ui::error("failed to set core.hooksPath");
            ui::hint("ensure you are inside a git repository and have write access");
            return 1;
        }
    }

    let code = write_files(&root, &selected, force, install_lfs, &mut changed);

    // ── Step 9: stage the changed files, also if a step failed ──────────────
    if stage(&root, &changed).is_err() {
        return 1;
    }
    code
}

/// Steps 3 to 8, and the Git LFS setup. Adds each file that it changes or removes to
/// `changed`, and an untracked `.git-std.toml`, also if it fails. Returns the exit code.
fn write_files(
    root: &Path,
    selected: &[&str],
    force: bool,
    install_lfs: bool,
    changed: &mut Vec<String>,
) -> i32 {
    // ── Step 3: write .hooks templates for Git hooks and lifecycle hooks ─────
    let git_hooks = KNOWN_HOOKS
        .iter()
        .map(|hook| (hook, generate_hooks_template(hook)));
    let lifecycle_hooks = LIFECYCLE_HOOKS
        .iter()
        .map(|hook| (hook, generate_lifecycle_hook_template(hook)));
    for (hook_name, content) in git_hooks.chain(lifecycle_hooks) {
        let name = format!(".githooks/{hook_name}.hooks");
        if matches!(
            write_file(root, &name, &content, force, changed),
            FileResult::Error
        ) {
            return 1;
        }
    }

    // ── Step 4: write shims — active for selected hooks, .off for the rest ──
    ui::blank();
    if write_shims(root, selected, force, changed).is_err() {
        return 1;
    }

    // ── Step 5 & 6: generate ./bootstrap and .githooks/bootstrap.hooks ───────
    match write_bootstrap_script(root, force, changed) {
        FileResult::Created => {
            ui::info(&format!("{}  {BOOTSTRAP_SCRIPT} created", ui::pass()));
        }
        FileResult::Skipped => {
            ui::info(&format!(
                "{}  {BOOTSTRAP_SCRIPT} already exists (use --force to overwrite)",
                ui::warn()
            ));
        }
        FileResult::Error => return 1,
    }

    match write_bootstrap_hooks(root, force, changed) {
        FileResult::Created => {
            ui::info(&format!("{}  {BOOTSTRAP_HOOKS_FILE} created", ui::pass()));
        }
        FileResult::Skipped => {
            ui::info(&format!(
                "{}  {BOOTSTRAP_HOOKS_FILE} already exists (use --force to overwrite)",
                ui::warn()
            ));
        }
        FileResult::Error => return 1,
    }

    // ── Step 7: create .git-std.toml ───────────────────────────────────────
    let had_config = root.join(CONFIG_FILE).symlink_metadata().is_ok();
    match write_config_file(root, force, changed) {
        FileResult::Created => {
            let done = if had_config { "updated" } else { "created" };
            ui::info(&format!("{}  {CONFIG_FILE} {done}", ui::pass()));
        }
        FileResult::Skipped => {
            ui::info(&format!("{}  {CONFIG_FILE} unchanged", ui::pass()));
        }
        FileResult::Error => return 1,
    }
    // The edits of a tracked file are not part of this setup.
    if crate::git::is_untracked(root, CONFIG_FILE) {
        changed.push(CONFIG_FILE.to_owned());
    }

    // ── Step 8: append post-clone section to README/AGENTS ───────────────────
    for doc in ["AGENTS.md", "README.md"] {
        match append_bootstrap_marker(root, doc) {
            Ok(true) => changed.push(doc.to_owned()),
            Ok(false) => {}
            Err(e) => {
                ui::error(&format!("cannot update {doc}: {e}"));
                return 1;
            }
        }
    }

    if install_lfs {
        install_lfs_at(root, changed)
    } else {
        0
    }
}

/// Configure Git LFS, and add the hook files that this changes to `changed`.
/// Returns the exit code.
fn install_lfs_at(root: &Path, changed: &mut Vec<String>) -> i32 {
    // The setup can enable the hook, which renames the `.off` file.
    let names = [
        PRE_PUSH_HOOKS_FILE,
        ".githooks/pre-push",
        ".githooks/pre-push.off",
    ];
    let states = || {
        names.map(|name| {
            let path = root.join(name);
            let permissions = path.metadata().map(|metadata| metadata.permissions());
            (std::fs::read(path).ok(), permissions.ok())
        })
    };
    let before = states();
    let code = super::lfs::install_at(root);
    for ((name, before), after) in names.into_iter().zip(before).zip(states()) {
        if before != after {
            changed.push(name.to_owned());
        }
    }
    code
}
