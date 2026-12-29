//! `git std doctor` — single "show me everything" command.
//!
//! Three sections: **Status**, **Hooks**, **Configuration**.
//! Problems surface as hints at the bottom. Absorbs the old `config` command.

mod config_section;
mod configuration;
mod hook_scripts;
mod hooks;
mod render;
mod status;

use std::path::Path;

use standard_githooks::HookCommand;

use super::lfs;
use crate::app::OutputFormat;
use crate::contract::{Diagnostic, print_json_error};
use crate::git::workdir;
use crate::ui;
use config_section::build_config_section;
use hooks::build_hooks_section;
use render::{render_json, render_text};
use status::build_status_section;

// ── Data model ───────────────────────────────────────────────────────────────

/// A collected hint to print after all sections.
struct Hint(String);

struct ToolVersion {
    name: &'static str,
    version: Option<String>,
    /// Optional update notice: "update available: X.Y.Z"
    update_notice: Option<String>,
}

/// A single hook entry for display.
struct HookEntry {
    name: &'static str,
    /// Whether the hook file calls git-std and has no known cause to fail. A lifecycle
    /// hook has no shim, so it is always enabled.
    enabled: bool,
    /// The state for the user.
    label: &'static str,
    commands: Vec<HookCommand>,
}

/// A single configuration row.
struct ConfigRow {
    key: &'static str,
    value: String,
    /// `true` = came from file (bold), `false` = default (plain/dim).
    from_file: bool,
}

// ── Entry point ───────────────────────────────────────────────────────────────

/// Run `git std doctor`. Returns the process exit code.
pub fn run(cwd: &Path, format: OutputFormat) -> i32 {
    let root = match workdir(cwd) {
        Ok(p) => p,
        Err(e) => {
            let message = format!("not a git repository: {e}");
            if format == OutputFormat::Json {
                return print_json_error(Diagnostic::operational("GITSTD-GIT-OPERATION", message));
            }
            ui::error(&message);
            return 2;
        }
    };

    // Resolve the actual repo root for config/hooks (handles worktrees + subfolders).
    let repo_root = root.clone();

    let (status_tools, status_hints) = build_status_section(&repo_root);
    let (hooks, hooks_hints) = build_hooks_section(&repo_root);
    let (config_rows, config_hints) = build_config_section(&repo_root);

    // Collect all hints
    let mut all_hints: Vec<Hint> = Vec::new();
    all_hints.extend(status_hints);
    all_hints.extend(hooks_hints);
    all_hints.extend(config_hints);

    if format == OutputFormat::Json {
        return render_json(&status_tools, &hooks, &config_rows, &all_hints);
    }

    render_text(&status_tools, &hooks, &config_rows, &all_hints)
}
