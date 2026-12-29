use yansi::Paint;

use standard_githooks::Prefix;

use super::{ConfigRow, Hint, HookEntry, ToolVersion};
use crate::contract::{ContractMetadata, Diagnostic, Severity};
use crate::ui;

// ── Text rendering ────────────────────────────────────────────────────────────

pub(super) fn render_text(
    tools: &[ToolVersion],
    hooks: &[HookEntry],
    config_rows: &[ConfigRow],
    hints: &[Hint],
) -> i32 {
    // Status section
    ui::blank();
    ui::info("Status");
    for tool in tools {
        match &tool.version {
            Some(ver) => {
                if let Some(notice) = &tool.update_notice {
                    ui::detail(&format!("{} {} ({})", tool.name, ver, notice));
                } else {
                    ui::detail(&format!("{} {}", tool.name, ver));
                }
            }
            None => {
                ui::detail(&format!("{} (not found)", tool.name));
            }
        }
    }

    // Hooks section
    if !hooks.is_empty() {
        ui::blank();
        ui::info("Hooks");
        for hook in hooks {
            let header = match hook.label {
                "enabled" => hook.name.to_owned(),
                label => format!("{} ({label})", hook.name),
            };
            ui::detail(&header);
            for cmd in &hook.commands {
                let sigil = match cmd.prefix {
                    Prefix::FailFast => "!",
                    Prefix::Advisory => "?",
                    Prefix::Fix => "~",
                    Prefix::Default => " ",
                };
                ui::check_line(sigil, &cmd.command);
            }
        }
    }

    // Configuration section
    ui::blank();
    ui::info("Configuration");

    // Compute column alignment
    let key_width = config_rows.iter().map(|r| r.key.len()).max().unwrap_or(0);

    for row in config_rows {
        let key_padded = format!("{:<width$}", row.key, width = key_width);
        if row.from_file {
            // Bold for explicit file values
            ui::detail(&format!("{}   {}", key_padded.bold(), row.value.bold()));
        } else {
            // Dim for defaults
            ui::detail(&format!("{}   {}", key_padded.dim(), row.value.dim()));
        }
    }

    // Hints at the bottom
    if !hints.is_empty() {
        ui::blank();
        for hint in hints {
            ui::hint(&hint.0);
        }
    }

    if hints.is_empty() { 0 } else { 1 }
}

// ── JSON rendering ────────────────────────────────────────────────────────────

pub(super) fn render_json(
    tools: &[ToolVersion],
    hooks: &[HookEntry],
    config_rows: &[ConfigRow],
    hints: &[Hint],
) -> i32 {
    let has_problems = !hints.is_empty();

    let status_json: Vec<serde_json::Value> = tools
        .iter()
        .map(|t| {
            let mut obj = serde_json::json!({
                "name": t.name,
            });
            if let Some(ref ver) = t.version {
                obj["version"] = serde_json::Value::String(ver.clone());
            }
            if let Some(ref notice) = t.update_notice {
                obj["update_notice"] = serde_json::Value::String(notice.clone());
            }
            obj
        })
        .collect();

    let hooks_json: Vec<serde_json::Value> = hooks
        .iter()
        .map(|h| {
            let commands_json: Vec<serde_json::Value> = h
                .commands
                .iter()
                .map(|c| {
                    serde_json::json!({
                        "command": c.command,
                        "sigil": match c.prefix {
                            Prefix::FailFast => "!",
                            Prefix::Advisory => "?",
                            Prefix::Fix => "~",
                            Prefix::Default => " ",
                        },
                    })
                })
                .collect();
            serde_json::json!({
                "name": h.name,
                "enabled": h.enabled,
                "commands": commands_json,
            })
        })
        .collect();

    let config_json: Vec<serde_json::Value> = config_rows
        .iter()
        .map(|r| {
            serde_json::json!({
                "key": r.key,
                "value": r.value,
                "source": if r.from_file { "file" } else { "default" },
            })
        })
        .collect();

    let hints_json: Vec<serde_json::Value> = hints
        .iter()
        .map(|h| serde_json::Value::String(h.0.clone()))
        .collect();

    let diagnostics: Vec<Diagnostic> = hints
        .iter()
        .map(|hint| Diagnostic {
            code: "GITSTD-DOCTOR-CHECK-FAILED",
            severity: Severity::Warning,
            message: hint.0.clone(),
        })
        .collect();

    let output = serde_json::json!({
        "schema_version": ContractMetadata::current().schema_version,
        "tool_version": ContractMetadata::current().tool_version,
        "status": if has_problems { "fail" } else { "pass" },
        "diagnostics": diagnostics,
        "sections": {
            "status": status_json,
            "hooks": hooks_json,
            "configuration": config_json,
        },
        "hints": hints_json,
    });

    println!("{output}");
    if has_problems { 1 } else { 0 }
}
