//! Load the configuration of a command, and report a file that cannot be used.

use std::path::Path;

use crate::app::{LintOutputFormat, OutputFormat};
use crate::config::{self, ProjectConfig, UnknownKeys};
use crate::contract::{Diagnostic, print_json_error};
use crate::ui;

/// Load the configuration of `root`.
///
/// If `.git-std.toml` exists and cannot be used, report it in `format` and
/// return the exit code: `text_exit` for a text report, else `2`.
///
/// With `UnknownKeys::Report`, a key that git-std does not know gives a
/// warning on stderr in every format, and the rest of the file applies.
pub fn load(
    root: &Path,
    format: LintOutputFormat,
    text_exit: i32,
    unknown_keys: UnknownKeys,
) -> Result<ProjectConfig, i32> {
    let loaded = config::load(root, unknown_keys).map_err(|message| match format {
        LintOutputFormat::Text => {
            ui::error(&message);
            text_exit
        }
        LintOutputFormat::Json => {
            print_json_error(Diagnostic::operational("GITSTD-IO-READ", &message))
        }
        LintOutputFormat::Sarif => super::lint::run_read_error_sarif(&message),
    })?;
    if let Some(keys) = &loaded.unknown_keys {
        ui::warning(&format!(".git-std.toml: {keys}"));
    }
    Ok(loaded.config)
}

/// The report format of a command that has no SARIF output.
pub fn report_format(format: OutputFormat) -> LintOutputFormat {
    match format {
        OutputFormat::Text => LintOutputFormat::Text,
        OutputFormat::Json => LintOutputFormat::Json,
    }
}
