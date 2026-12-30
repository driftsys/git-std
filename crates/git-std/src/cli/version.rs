//! `git std version` — lightweight, scriptable version queries.
//!
//! Queries the current version from the latest git tag, and optionally
//! computes derived information such as the next version, bump label,
//! version code, or a cargo-style describe string.

mod code;
mod history;
mod next;
mod stops;

use code::{calver_code, semver_code};

use std::path::Path;

use crate::app::OutputFormat;
use crate::cli::bump::latest_release;
use crate::config::{ProjectConfig, Scheme, check_version_file_patterns};
use crate::contract::{ContractMetadata, Diagnostic, print_json_error};
use crate::git;
use crate::ui;

/// Options for the version subcommand.
pub struct VersionOptions {
    /// Print cargo-style describe string (distance + hash + dirty flag).
    pub describe: bool,
    /// Print the next version, as `git std bump` plans it: from the conventional
    /// commits since the last tag, the next patch version with `scheme = "patch"`,
    /// or from the date of today with `scheme = "calver"`.
    /// Stops with the message of `git std bump` in some states in which the bump
    /// stops: a fault of the configuration or of a version file, or a tag of
    /// this version that exists, is invalid or differs only in letter case
    /// from an existing tag, or whose directory below refs/tags has another
    /// letter case, on a file system that ignores letter case.
    /// The usage guide lists these states.
    /// In text mode, a tag is optional unless you add `--describe` or `--code`.
    pub next: bool,
    /// Print the bump label: major, minor or patch; calver with
    /// `scheme = "calver"`; none if there is no release to make.
    /// Stops where `--next` stops.
    /// In text mode, a tag is optional unless you add `--describe` or `--code`.
    pub label: bool,
    /// Print the version code integer.
    pub code: bool,
    /// Output format.
    pub format: OutputFormat,
}

/// Run the version subcommand. Returns the process exit code.
pub fn run(config: &ProjectConfig, opts: &VersionOptions) -> i32 {
    let dir = Path::new(".");

    match config.scheme {
        Scheme::Calver => run_calver(config, opts, dir),
        _ => run_semver(config, opts, dir),
    }
}

// ---------------------------------------------------------------------------
// Semver path
// ---------------------------------------------------------------------------

fn run_semver(config: &ProjectConfig, opts: &VersionOptions, dir: &Path) -> i32 {
    // The version files can decide which tag is the latest release.
    if let Err(message) = check_version_file_patterns(config) {
        return print_error(opts, "GITSTD-IO-READ", message);
    }

    let current = match latest_release(dir, config) {
        Ok(Some((oid, ver))) => (oid, ver),
        Ok(None) => {
            return next::without_tag(dir, config, opts, "no version tag found for this branch");
        }
        Err(e) => {
            return print_error(opts, "GITSTD-GIT-OPERATION", e.to_string());
        }
    };

    let (tag_oid, cur_ver) = &current;

    let version_str = cur_ver.to_string();
    if let Some(exit) = history::incomplete_range(
        dir,
        opts,
        &config.versioning.tag_prefix,
        tag_oid,
        &version_str,
        || Ok(semver_code(cur_ver)),
    ) {
        return exit;
    }
    let describe_str = if opts.describe {
        match build_describe(dir, tag_oid, &version_str) {
            Ok(s) => Some(s),
            Err(e) => {
                return print_error(opts, "GITSTD-GIT-OPERATION", e);
            }
        }
    } else {
        None
    };

    stops::plan_and_print_tagged_version(
        dir,
        config,
        opts,
        &version_str,
        describe_str.as_deref(),
        || Ok(semver_code(cur_ver)),
        || {
            let head = git::head_oid(dir)
                .map_err(|e| print_error(opts, "GITSTD-GIT-OPERATION", e.to_string()))?;
            next::from_commits(dir, config, cur_ver, &head, Some(tag_oid))
                .map_err(|e| print_error(opts, "GITSTD-GIT-OPERATION", e))
        },
    )
}

// ---------------------------------------------------------------------------
// Calver path
// ---------------------------------------------------------------------------

fn run_calver(config: &ProjectConfig, opts: &VersionOptions, dir: &Path) -> i32 {
    let tag_prefix = &config.versioning.tag_prefix;

    let current = match git::find_latest_calver_tag(dir, tag_prefix) {
        Ok(Some((oid, ver))) => (oid, ver),
        Ok(None) => return next::without_tag(dir, config, opts, "no version tag found"),
        Err(e) => {
            return print_error(opts, "GITSTD-GIT-OPERATION", e.to_string());
        }
    };

    let (tag_oid, cur_ver) = &current;
    if let Some(exit) = history::incomplete_range(dir, opts, tag_prefix, tag_oid, cur_ver, || {
        calver_code(cur_ver)
    }) {
        return exit;
    }

    let describe_str = if opts.describe {
        match build_describe(dir, tag_oid, cur_ver) {
            Ok(s) => Some(s),
            Err(e) => {
                return print_error(opts, "GITSTD-GIT-OPERATION", e);
            }
        }
    } else {
        None
    };

    stops::plan_and_print_tagged_version(
        dir,
        config,
        opts,
        cur_ver,
        describe_str.as_deref(),
        || calver_code(cur_ver),
        || {
            let has_release = next::has_calver_release(dir, config, tag_oid)
                .map_err(|e| print_error(opts, "GITSTD-GIT-OPERATION", e.to_string()))?;
            if !has_release {
                return Ok((cur_ver.clone(), "none".to_string()));
            }
            let version = next::calver(config, Some(cur_ver))
                .map_err(|e| print_error(opts, "GITSTD-INVALID-ARGUMENT", e))?;
            Ok((version, "calver".to_string()))
        },
    )
}

// ---------------------------------------------------------------------------
// Helpers — describe
// ---------------------------------------------------------------------------

/// Build a cargo-style describe string: `<version>[-dev.<N>][+<hash>[.dirty]]`.
///
/// - `-dev.N` is appended when HEAD is N commits ahead of the tag.
/// - `+<hash>` is appended when HEAD is ahead of the tag.
/// - `.dirty` is appended when the working tree has uncommitted changes.
fn build_describe(dir: &Path, tag_oid: &str, version: &str) -> Result<String, String> {
    let head_oid = git::head_oid(dir).map_err(|e| e.to_string())?;

    // Count commits between tag and HEAD.
    let commits = git::walk_commits(dir, &head_oid, Some(tag_oid)).map_err(|e| e.to_string())?;
    let distance = commits.len();

    let is_dirty = git::is_working_tree_dirty(dir).map_err(|e| e.to_string())?;

    // Short hash — use first 7 hex digits of HEAD.
    let short_hash = if head_oid.len() >= 7 {
        &head_oid[..7]
    } else {
        &head_oid
    };

    let mut result = version.to_string();

    if distance > 0 {
        result.push_str(&format!("-dev.{distance}"));
    }

    if distance > 0 || is_dirty {
        result.push('+');
        result.push_str(&format!("g{short_hash}"));
        if is_dirty {
            result.push_str(".dirty");
        }
    }

    Ok(result)
}

// ---------------------------------------------------------------------------
// Output rendering
// ---------------------------------------------------------------------------

fn print_text(
    opts: &VersionOptions,
    version: &str,
    describe: Option<&str>,
    next: Option<&str>,
    label: Option<&str>,
    code: Option<u64>,
) -> i32 {
    // When multiple flags are set, print all requested fields.
    // When no flag is set (bare call), print just the version.
    let any_flag = opts.describe || opts.next || opts.label || opts.code;

    if !any_flag {
        println!("{version}");
        return 0;
    }

    if opts.describe
        && let Some(d) = describe
    {
        println!("{d}");
    }
    if opts.next
        && let Some(n) = next
    {
        println!("{n}");
    }
    if opts.label
        && let Some(l) = label
    {
        println!("{l}");
    }
    if opts.code
        && let Some(c) = code
    {
        println!("{c}");
    }

    0
}

fn print_json(
    version: &str,
    describe: Option<&str>,
    next: Option<&str>,
    label: Option<&str>,
    code: Option<u64>,
    warning: Option<Diagnostic>,
) {
    let mut obj = serde_json::json!({
        "schema_version": ContractMetadata::current().schema_version,
        "tool_version": ContractMetadata::current().tool_version,
        "status": "success",
        "version": version,
        "describe": describe,
        "next": next,
        "label": label,
        "code": code,
    });
    if let Some(warning) = warning {
        obj["diagnostics"] = serde_json::json!([warning]);
    }
    println!("{obj}");
}

fn print_error(opts: &VersionOptions, code: &'static str, message: impl Into<String>) -> i32 {
    let message = message.into();
    if opts.format == OutputFormat::Json {
        print_json_error(Diagnostic::operational(code, message))
    } else {
        ui::error(&message);
        1
    }
}
