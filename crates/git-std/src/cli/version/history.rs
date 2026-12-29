//! Handle version queries that read an incomplete range.

use super::{VersionOptions, print_error, print_json};
use crate::app::OutputFormat;
use crate::cli::incomplete_history::{CODE, HINT, message};
use crate::contract::{Diagnostic, Severity};
use crate::git::shallow::Shallow;
use crate::ui;
use std::path::Path;

/// Return `None` if the query can continue. For an incomplete range, print
/// the text refusal and return `Some(1)`, or print a JSON success document
/// with a warning and return `Some(0)`. On error, return the reported exit code.
pub(super) fn incomplete_range(
    dir: &Path,
    opts: &VersionOptions,
    prefix: &str,
    tag_oid: &str,
    version: &str,
    code: impl FnOnce() -> Result<u64, String>,
) -> Option<i32> {
    if opts.format == OutputFormat::Text && !(opts.next || opts.label || opts.describe) {
        return None;
    }
    match Shallow::read(dir)
        .and_then(|history| history.is_complete(dir, "HEAD", &[tag_oid], false, Some(tag_oid)))
    {
        Ok(true) => return None,
        Err(error) => return Some(print_error(opts, "GITSTD-GIT-OPERATION", error.to_string())),
        Ok(false) => {}
    }
    let message = message(Some(&format!("{prefix}{version}")));
    if opts.format == OutputFormat::Text {
        ui::error(&message);
        ui::hint(HINT);
        return Some(1);
    }
    let code = match code() {
        Ok(value) => value,
        Err(error) => return Some(print_error(opts, "GITSTD-INVALID-ARGUMENT", error)),
    };
    let warning = Diagnostic {
        code: CODE,
        severity: Severity::Warning,
        message,
    };
    print_json(version, None, None, None, Some(code), Some(warning));
    Some(0)
}
