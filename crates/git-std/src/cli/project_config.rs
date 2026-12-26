//! Load the configuration of a command, and report a file that cannot be used.

use std::path::Path;

use crate::app::{LintOutputFormat, OutputFormat};
use crate::config::{self, ProjectConfig};
use crate::contract::{Diagnostic, print_json_error};
use crate::ui;

/// Load the configuration of `root`.
///
/// If `.git-std.toml` exists and cannot be used, report it in `format` and
/// return the exit code: `text_exit` for a text report, else `2`.
pub fn load(root: &Path, format: LintOutputFormat, text_exit: i32) -> Result<ProjectConfig, i32> {
    config::load(root).map_err(|message| match format {
        LintOutputFormat::Text => {
            ui::error(&message);
            text_exit
        }
        LintOutputFormat::Json => {
            print_json_error(Diagnostic::operational("GITSTD-IO-READ", &message))
        }
        LintOutputFormat::Sarif => super::lint::run_read_error_sarif(&message),
    })
}

/// The report format of a command that has no SARIF output.
pub fn report_format(format: OutputFormat) -> LintOutputFormat {
    match format {
        OutputFormat::Text => LintOutputFormat::Text,
        OutputFormat::Json => LintOutputFormat::Json,
    }
}
