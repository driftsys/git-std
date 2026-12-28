use serde::Serialize;
use yansi::Paint;

use standard_githooks::{
    HookCommand, HookMode, KNOWN_HOOKS, Prefix, default_mode, split_delete_marker,
};

use crate::app::OutputFormat;
use crate::contract::ContractMetadata;
use crate::ui;

use super::{HookScript, ScriptKind, read_and_parse_hooks};

/// JSON output schema for a single hook command.
#[derive(Serialize)]
struct HookCommandJson {
    command: String,
    prefix: &'static str,
    #[serde(rename = "delete", skip_serializing_if = "std::ops::Not::not")]
    has_delete_marker: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    glob: Option<String>,
}

/// JSON output schema for a single hook.
#[derive(Serialize)]
struct HookJson {
    #[serde(flatten)]
    metadata: ContractMetadata,
    name: String,
    enabled: bool,
    mode: &'static str,
    commands: Vec<HookCommandJson>,
}

fn prefix_label(prefix: Prefix) -> &'static str {
    match prefix {
        Prefix::FailFast => "fail-fast",
        Prefix::Advisory => "advisory",
        Prefix::Fix => "fix",
        Prefix::Default => "default",
    }
}

/// Run the `hook list` subcommand. Returns the process exit code.
///
/// Shows all known hooks with their state and their commands.
pub fn list(format: OutputFormat) -> i32 {
    let hooks_dir = match super::hooks_dir_for(format) {
        Ok(d) => d,
        Err(code) => return code,
    };

    if !hooks_dir.exists() {
        if format == OutputFormat::Json {
            println!("[]");
        } else {
            ui::info("no hooks installed — run 'git std init'");
        }
        return 0;
    }

    if format == OutputFormat::Json {
        return list_json(&hooks_dir);
    }

    for (i, hook_name) in KNOWN_HOOKS.iter().enumerate() {
        if i > 0 {
            ui::blank();
        }

        let active = HookScript::read(&hooks_dir.join(hook_name), hook_name);
        let label = active.label();
        let status_label = if active.is_enabled() {
            label.green().to_string()
        } else {
            label.dim().to_string()
        };

        let template_path = hooks_dir.join(format!("{hook_name}.hooks"));
        let commands: Vec<HookCommand> = if template_path.exists() {
            read_and_parse_hooks(&hooks_dir, hook_name).unwrap_or_default()
        } else {
            vec![]
        };

        let mode = default_mode(hook_name);
        let mode_label = match mode {
            HookMode::Collect => "collect mode",
            HookMode::FailFast => "fail-fast mode",
        };

        ui::info(&format!("{hook_name} ({mode_label}) [{status_label}]:"));

        // The runner fails without the file. As `git std doctor`, give no 'create the
        // file' remedy for a link without a target: only a name that is not there is
        // missing. A shim does nothing but call the runner, so the hook fails, and an
        // empty file corrects it. A custom script can have a guard or ignore the exit
        // code, so the line says only what is known, without a remedy.
        let is_missing = matches!(
            template_path.symlink_metadata(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound
        );
        if active.is_enabled() && is_missing {
            let file = format!(".githooks/{hook_name}.hooks");
            ui::detail(&if active.kind == ScriptKind::Shim {
                format!(
                    "{file} is missing: the hook fails \u{2014} create the file; it can be empty"
                )
            } else {
                format!("{file} is missing: 'git std hook run {hook_name}' fails without it")
            });
        } else if commands.is_empty() {
            ui::detail("(no commands)");
        } else {
            // Compute max command width for dynamic glob alignment.
            let max_cmd_width = commands
                .iter()
                .filter(|c| c.glob.is_some())
                .map(|c| command_display(c).len())
                .max()
                .unwrap_or(0);
            // Minimum column width of 48, with at least 4 chars padding.
            let col_width = max_cmd_width.max(48);

            for cmd in &commands {
                let command = command_display(cmd);

                let display = if let Some(ref glob) = cmd.glob {
                    let padding = if command.len() < col_width {
                        col_width - command.len()
                    } else {
                        4
                    };
                    format!("{command}{:width$}{glob}", "", width = padding)
                } else {
                    command
                };

                ui::detail(&display);
            }
        }
    }

    0
}

fn list_json(hooks_dir: &std::path::Path) -> i32 {
    let hooks: Vec<HookJson> = KNOWN_HOOKS
        .iter()
        .map(|hook_name| {
            let active = HookScript::read(&hooks_dir.join(hook_name), hook_name);
            let template_path = hooks_dir.join(format!("{hook_name}.hooks"));
            let commands: Vec<HookCommand> = if template_path.exists() {
                read_and_parse_hooks(hooks_dir, hook_name).unwrap_or_default()
            } else {
                vec![]
            };
            let mode = default_mode(hook_name);

            HookJson {
                metadata: ContractMetadata::current(),
                name: hook_name.to_string(),
                enabled: active.is_enabled(),
                mode: match mode {
                    HookMode::Collect => "collect",
                    HookMode::FailFast => "fail-fast",
                },
                commands: commands
                    .iter()
                    .map(|command| {
                        let (has_delete_marker, command_text) =
                            split_delete_marker(&command.command);
                        HookCommandJson {
                            command: command_text.to_string(),
                            prefix: prefix_label(command.prefix),
                            has_delete_marker,
                            glob: command.glob.clone(),
                        }
                    })
                    .collect(),
            }
        })
        .collect();

    println!("{}", serde_json::to_string(&hooks).unwrap());
    0
}

fn command_display(command: &HookCommand) -> String {
    let prefix = match command.prefix {
        Prefix::FailFast => "!",
        Prefix::Advisory => "?",
        Prefix::Fix => "~",
        Prefix::Default => " ",
    };
    let (has_delete_marker, command_text) = split_delete_marker(&command.command);
    let delete_marker = if has_delete_marker { "[delete] " } else { "" };
    format!("{prefix} {delete_marker}{command_text}")
}
