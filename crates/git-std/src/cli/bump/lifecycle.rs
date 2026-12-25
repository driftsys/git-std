use standard_githooks::{Prefix, parse, parse_unfiltered, split_delete_marker};

use crate::app::OutputFormat;
use crate::cli::hook::{exec_sh, exec_sh_capture};
use crate::{git, ui};

/// Run a bump lifecycle hook file (`.githooks/<hook>.hooks`).
///
/// Returns `Ok(())` if all required commands passed (or the file does not
/// exist), or `Err(exit_code)` if a required command failed, or a line is
/// invalid, and the bump should be aborted.
///
/// - Missing hook file → silently skipped (not an error).
/// - Advisory commands (`?`) → warning printed, bump continues.
/// - Every other command (`!`, `~` or default) → non-zero exit aborts the bump.
/// - Fix commands (`~`) → treated as `!`, with a warning.
/// - `[delete]` marker → ignored, but a `!` after it is an invalid line.
/// - Trailing pattern → a part of the command, not a glob filter. The command
///   fails if [`matches_a_file`] finds no file for it.
///
/// `extra_args` are passed as positional arguments after the command
/// (used by `post-version` to pass the new version string).
pub(super) fn run_lifecycle_hook(
    hook_name: &str,
    extra_args: &[&str],
    format: OutputFormat,
) -> Result<(), i32> {
    // Honour the same skip-all-hooks escape hatch as `git std hook run`.
    if let Ok(val) = std::env::var("GIT_STD_SKIP_HOOKS")
        && (val == "1" || val.eq_ignore_ascii_case("true"))
    {
        return Ok(());
    }

    let cwd = std::env::current_dir().unwrap_or_default();
    let hooks_dir = match git::workdir(&cwd) {
        Ok(root) => root.join(".githooks"),
        Err(_) => {
            ui::error("bare repository not supported");
            return Err(1);
        }
    };

    let hooks_file = hooks_dir.join(format!("{hook_name}.hooks"));

    // Silently skip if the hook file does not exist.
    if !hooks_file.exists() {
        return Ok(());
    }

    let content = match std::fs::read_to_string(&hooks_file) {
        Ok(c) => c,
        Err(e) => {
            ui::error(&format!("cannot read {}: {e}", hooks_file.display()));
            return Err(2);
        }
    };

    let commands = parse_unfiltered(&content);
    if commands.is_empty() {
        return Ok(());
    }
    if commands.iter().any(|cmd| cmd.prefix == Prefix::Fix) {
        ui::warning("~ prefix is only supported in pre-commit — treating as !");
    }

    // `parse` gives the same commands, with the trailing pattern of each.
    for (cmd, filtered) in commands.iter().zip(parse(&content)) {
        let (has_delete_marker, command) = split_delete_marker(&cmd.command);
        if has_delete_marker && command.starts_with('!') {
            ui::error(&format!(
                "{hook_name}.hooks: the prefix must come before [delete]: {}",
                cmd.command
            ));
            return Err(1);
        }
        if let Some(pattern) = filtered.glob.filter(|pattern| !matches_a_file(pattern)) {
            let message = format!("{command}: `{pattern}` matches no file");
            if cmd.prefix == Prefix::Advisory {
                ui::warning(&message);
                continue;
            }
            ui::error(&message);
            ui::hint(&format!(
                "a pattern is not a filter during a bump: remove it from .githooks/{hook_name}.hooks, or quote it to pass it unchanged; end the line with `;` to skip this check"
            ));
            return Err(1);
        }
        let (exit_code, captured) = if format == OutputFormat::Json {
            let (code, output) = exec_sh_capture(command, extra_args);
            (code, Some(output))
        } else {
            (exec_sh(command, extra_args), None)
        };
        if let Some(output) = captured
            && !output.is_empty()
        {
            ui::detail(&output);
        }
        let success = exit_code == Some(0);
        let is_advisory = cmd.prefix == Prefix::Advisory;

        if success {
            ui::info(&format!("{} {command}", ui::pass()));
        } else if is_advisory {
            let info = match exit_code {
                Some(code) => format!("(advisory, exit {code})"),
                None => "(advisory, killed)".to_string(),
            };
            ui::info(&format!("{} {command} {info}", ui::warn()));
        } else {
            let info = match exit_code {
                Some(code) => format!("(exit {code})"),
                None => "(killed)".to_string(),
            };
            ui::error(&format!("hook command failed: {command} {info}"));
            ui::hint(&format!(
                "to disable this command: comment it out in .githooks/{hook_name}.hooks"
            ));
            return Err(1);
        }
    }

    Ok(())
}

/// Tell whether `sh` expands a trailing pattern to a file in the current
/// directory, before the command runs.
///
/// A pattern that is an option, or that has a character with another meaning
/// for `sh`, such as a quote, is not a plain file pattern: the answer is `true`.
fn matches_a_file(pattern: &str) -> bool {
    let is_plain = |c: char| c.is_alphanumeric() || "*?[]{},!^-_./+@%=:~".contains(c);
    if pattern.starts_with('-') || !pattern.chars().all(is_plain) {
        return true;
    }
    let script = format!(
        "for file in {pattern}; do [ -e \"$file\" ] || [ -L \"$file\" ] && exit 0; done; exit 1"
    );
    exec_sh_capture(&script, &[] as &[&str]).0 != Some(1)
}
