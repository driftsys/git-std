//! Release checks shared by version queries for the project and monorepo root.

use std::path::Path;

use super::{VersionOptions, print_error, print_json, print_text};
use crate::app::OutputFormat;
use crate::cli::bump::{check_base_files, check_readable, existing_tag_error};
use crate::config::ProjectConfig;
use crate::contract::{Diagnostic, Severity};
use crate::{git, ui};

fn warning(code: &'static str, message: String) -> Diagnostic {
    Diagnostic {
        code,
        severity: Severity::Warning,
        message,
    }
}

/// Check the files still to validate, then the proposed tag.
pub(super) fn release(
    dir: &Path,
    root: Option<&Path>,
    config: &ProjectConfig,
    version: &str,
) -> Result<Option<Diagnostic>, git::GitError> {
    if let Some(root) = root
        && let Err(failure) = check_base_files(root, config)
    {
        let code = if failure.is_read() {
            "GITSTD-IO-READ"
        } else {
            "GITSTD-IO-WRITE"
        };
        return Ok(Some(warning(code, failure.message(root))));
    }
    let tag = format!("{}{version}", config.versioning.tag_prefix);
    Ok(existing_tag_error(dir, [tag.as_str()], false)?
        .map(|message| warning("GITSTD-BUMP-PLAN", message)))
}

/// Keep current fields available when a release check stops the plan.
pub(super) fn tagged(
    dir: &Path,
    config: &ProjectConfig,
    opts: &VersionOptions,
    version: &str,
    describe: Option<&str>,
    code: impl FnOnce() -> Result<u64, String>,
    plan: impl FnOnce() -> Result<(String, String), i32>,
) -> i32 {
    let mut next = None;
    let mut label = None;
    let mut stop = None;
    if opts.next || opts.label || opts.format == OutputFormat::Json {
        let root = git::workdir(dir).ok();
        if let Some(root) = root.as_deref()
            && let Err(failure) = check_readable(root, config, false)
        {
            stop = Some(warning("GITSTD-IO-READ", failure.message(root)));
        } else {
            let (proposed, level) = match plan() {
                Ok(pair) => pair,
                Err(exit) => return exit,
            };
            if level != "none" {
                stop = match release(dir, root.as_deref(), config, &proposed) {
                    Ok(stop) => stop,
                    Err(e) => return print_error(opts, "GITSTD-GIT-OPERATION", e.to_string()),
                };
            }
            if stop.is_none() {
                next = Some(proposed);
                label = Some(level);
            }
        }
    }
    if opts.format == OutputFormat::Text
        && let Some(stop) = &stop
    {
        ui::error(&stop.message);
        return 1;
    }
    let code = if opts.code || opts.format == OutputFormat::Json {
        match code() {
            Ok(value) => Some(value),
            Err(e) => return print_error(opts, "GITSTD-INVALID-ARGUMENT", e),
        }
    } else {
        None
    };
    let next = next.as_deref();
    let label = label.as_deref();
    match opts.format {
        OutputFormat::Text => print_text(opts, version, describe, next, label, code),
        OutputFormat::Json => {
            print_json(version, describe, next, label, code, stop);
            0
        }
    }
}
