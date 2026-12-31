//! Release checks shared by version queries for the project and monorepo root.

use std::path::Path;

use super::{VersionOptions, print_error, print_json, print_text};
use crate::app::OutputFormat;
use crate::cli::bump::{
    check_base_files, check_base_pattern_writes, check_readable, check_workspace,
    planned_tag_error, require_packages,
};
use crate::config::{ProjectConfig, Scheme, check_version_file_patterns};
use crate::contract::{Diagnostic, Severity};
use crate::{git, ui};

/// A reason the bump cannot plan the requested version.
pub(super) struct Stop {
    pub(super) code: &'static str,
    pub(super) message: String,
}

impl Stop {
    fn read(message: String) -> Self {
        Self {
            code: "GITSTD-IO-READ",
            message,
        }
    }

    fn plan(message: impl Into<String>) -> Self {
        Self {
            code: "GITSTD-BUMP-PLAN",
            message: message.into(),
        }
    }

    fn into_warning(self) -> Diagnostic {
        Diagnostic {
            code: self.code,
            severity: Severity::Warning,
            message: self.message,
        }
    }
}

/// Check the configuration even when no commit calls for a release.
pub(super) fn check_configuration(root: Option<&Path>, config: &ProjectConfig) -> Result<(), Stop> {
    // Semver and patch already checked the patterns before tag lookup.
    if config.scheme == Scheme::Calver {
        check_version_file_patterns(config).map_err(Stop::read)?;
    }
    if let Some(root) = root {
        check_readable(root, config, false).map_err(|failure| Stop::read(failure.message(root)))?;
        check_workspace(root, config).map_err(Stop::plan)?;
        if config.monorepo {
            require_packages(root, config).map_err(Stop::plan)?;
        }
    }
    Ok(())
}

/// Check the files still to validate, then the proposed tag.
pub(super) fn release(
    dir: &Path,
    root: Option<&Path>,
    config: &ProjectConfig,
    current: Option<&str>,
    version: &str,
) -> Result<Option<Stop>, git::GitError> {
    if let Some(root) = root
        && let Err(failure) = check_base_files(root, config)
            .and_then(|()| check_base_pattern_writes(root, config, current, version))
    {
        let code = if failure.is_read() {
            "GITSTD-IO-READ"
        } else {
            "GITSTD-IO-WRITE"
        };
        return Ok(Some(Stop {
            code,
            message: failure.message(root),
        }));
    }
    let tag = format!("{}{version}", config.versioning.tag_prefix);
    Ok(planned_tag_error(dir, [tag.as_str()], false, true)?.map(Stop::plan))
}

/// Keep current fields available when a release check stops the plan.
pub(super) fn plan_and_print_tagged_version(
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
        if let Err(failure) = check_configuration(root.as_deref(), config) {
            stop = Some(failure);
        } else {
            let (proposed, level) = match plan() {
                Ok(pair) => pair,
                Err(exit) => return exit,
            };
            if level != "none" {
                stop = match release(dir, root.as_deref(), config, Some(version), &proposed) {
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
            print_json(
                version,
                describe,
                next,
                label,
                code,
                stop.map(Stop::into_warning),
            );
            0
        }
    }
}
