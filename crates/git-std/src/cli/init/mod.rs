//! `git std init` — single maintainer setup command.
//!
//! Sets up the hooks, the bootstrap script and the configuration.
//! Steps:
//! 1. Create `.githooks/` directory.
//! 2. Set `core.hooksPath` to `.githooks`.
//! 3. Write `.hooks` templates (pre-commit, commit-msg, pre-push).
//! 4. Prompt which hooks to enable, write shims.
//! 5. Generate `./bootstrap` script.
//! 6. Generate `.githooks/bootstrap.hooks`.
//! 7. Create `.git-std.toml` with taplo schema directive. An existing file
//!    stays as it is, except with `--force`, which replaces it. One that cannot
//!    be read stops `init`, except with `--force`.
//! 8. Append post-clone section to README/AGENTS (if found).
//! 9. Stage these files, and an untracked `.git-std.toml` that is not ignored.

mod bootstrap;
mod scaffold;
#[cfg(test)]
mod skill_guards;

use std::io::IsTerminal;
use std::process::Command;

use inquire::MultiSelect;
use yansi::Paint;

use standard_githooks::{KNOWN_HOOKS, generate_hooks_template, generate_shim};

use super::hook::LIFECYCLE_HOOKS;
use crate::ui;

use bootstrap::{append_bootstrap_marker, write_bootstrap_hooks, write_bootstrap_script};
use scaffold::{generate_lifecycle_hook_template, is_config_readable, write_config_file};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

const BOOTSTRAP_HOOKS_FILE: &str = ".githooks/bootstrap.hooks";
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

    if refresh {
        match write_config_file(&root, false) {
            FileResult::Created => {
                let _ = Command::new("git")
                    .current_dir(&root)
                    .args(["add", "--", CONFIG_FILE])
                    .status();
                ui::info(&format!("{}  {CONFIG_FILE} created", ui::pass()));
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

    // ── Step 3: write .hooks templates for every known hook ──────────────────
    for hook_name in KNOWN_HOOKS {
        let template_path = hooks_dir.join(format!("{hook_name}.hooks"));
        if !template_path.exists() || force {
            let content = generate_hooks_template(hook_name);
            if let Err(e) = std::fs::write(&template_path, &content) {
                ui::error(&format!("cannot write {}: {e}", template_path.display()));
                return 1;
            }
        }
    }

    // ── Step 3b: write lifecycle hook templates ──────────────────────────────
    for hook_name in LIFECYCLE_HOOKS {
        let template_path = hooks_dir.join(format!("{hook_name}.hooks"));
        if !template_path.exists() || force {
            let content = generate_lifecycle_hook_template(hook_name);
            if let Err(e) = std::fs::write(&template_path, &content) {
                ui::error(&format!("cannot write {}: {e}", template_path.display()));
                return 1;
            }
        }
    }

    // ── Step 4: write shims for the resolved hook selection ─────────────────
    ui::blank();

    // Write shims — active for selected, .off for the rest
    for hook_name in KNOWN_HOOKS {
        let shim_content = generate_shim(hook_name);
        let enabled = selected.contains(hook_name);

        let active_path = hooks_dir.join(hook_name);
        let off_path = hooks_dir.join(format!("{hook_name}.off"));

        // Remove stale counterpart
        if enabled {
            let _ = std::fs::remove_file(&off_path);
        } else {
            let _ = std::fs::remove_file(&active_path);
        }

        let shim_path = if enabled { &active_path } else { &off_path };

        if let Err(e) = std::fs::write(shim_path, &shim_content) {
            ui::error(&format!("cannot write {}: {e}", shim_path.display()));
            return 1;
        }

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let perms = std::fs::Permissions::from_mode(0o755);
            if let Err(e) = std::fs::set_permissions(shim_path, perms) {
                ui::error(&format!(
                    "cannot set permissions on {}: {e}",
                    shim_path.display()
                ));
                return 1;
            }
        }

        let status_label = if enabled {
            "enabled ".green().to_string()
        } else {
            "disabled".dim().to_string()
        };

        ui::info(&format!("{}  {hook_name:<22} {status_label}", ui::pass()));
    }

    // ── Step 5 & 6: generate ./bootstrap and .githooks/bootstrap.hooks ───────
    let mut staged: Vec<&str> = Vec::new();

    match write_bootstrap_script(&root, force) {
        FileResult::Created => {
            staged.push(BOOTSTRAP_SCRIPT);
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

    match write_bootstrap_hooks(&root, force) {
        FileResult::Created => {
            staged.push(BOOTSTRAP_HOOKS_FILE);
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
    let had_config = root.join(CONFIG_FILE).exists();
    match write_config_file(&root, force) {
        FileResult::Created => {
            staged.push(CONFIG_FILE);
            let done = if had_config { "updated" } else { "created" };
            ui::info(&format!("{}  {CONFIG_FILE} {done}", ui::pass()));
        }
        FileResult::Skipped => {
            // The edits of a tracked file are not part of this setup.
            if crate::git::is_untracked(&root, CONFIG_FILE) {
                staged.push(CONFIG_FILE);
            }
            ui::info(&format!("{}  {CONFIG_FILE} unchanged", ui::pass()));
        }
        FileResult::Error => return 1,
    }

    // ── Step 8: append post-clone section to README/AGENTS ───────────────────
    for doc in &["AGENTS.md", "README.md"] {
        let doc_path = root.join(doc);
        if doc_path.exists() {
            if let Err(e) = append_bootstrap_marker(&doc_path) {
                ui::error(&format!("cannot update {doc}: {e}"));
                return 1;
            }
            staged.push(doc);
        }
    }

    if install_lfs && super::lfs::install_at(&root) != 0 {
        return 1;
    }

    // ── Step 9: stage all created/modified files ────────────────────────────
    // Always stage .githooks/ (shims + templates) plus any other created files.
    let mut cmd = Command::new("git");
    cmd.current_dir(&root).arg("add").arg("--").arg(".githooks");
    for f in &staged {
        cmd.arg(f);
    }
    if let Err(e) = cmd.status() {
        ui::warning(&format!("git add failed: {e} — stage files manually"));
    }

    0
}
