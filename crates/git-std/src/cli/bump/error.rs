use std::path::Path;

use crate::app::OutputFormat;
use crate::contract::{Diagnostic, print_json_error, print_json_error_with_exit};
use crate::ecosystem::VersionFileFailure;
use crate::{git, ui};

use super::BumpOptions;

pub(super) fn machine_or_human_error(
    opts: &BumpOptions,
    code: &'static str,
    message: impl Into<String>,
    exit_code: i32,
) -> i32 {
    let message = message.into();
    if opts.format == OutputFormat::Json {
        if exit_code == 2 {
            print_json_error(Diagnostic::operational(code, message))
        } else {
            print_json_error_with_exit(Diagnostic::operational(code, message), exit_code)
        }
    } else {
        ui::error(&message);
        exit_code
    }
}

/// Report a failed Git operation and return the exit code.
pub(super) fn git_failure(opts: &BumpOptions, message: impl Into<String>) -> i32 {
    machine_or_human_error(opts, "GITSTD-GIT-OPERATION", message, 2)
}

/// Report a version whose planned tag cannot be created, and
/// return the exit code. Not with `--release-as` if the bump creates no tag.
pub(super) fn refuse_existing_tag<'a>(
    dir: &Path,
    opts: &BumpOptions,
    names: impl IntoIterator<Item = &'a str>,
) -> Result<(), i32> {
    if opts.release_as.is_some() && (opts.no_tag || opts.no_commit) {
        return Ok(());
    }
    match planned_tag_error(
        dir,
        names,
        opts.stable.is_some(),
        !(opts.no_tag || opts.no_commit),
    ) {
        Ok(None) => Ok(()),
        Ok(Some(message)) => Err(machine_or_human_error(opts, "GITSTD-BUMP-PLAN", message, 2)),
        Err(error) => Err(git_failure(opts, error.to_string())),
    }
}

/// Return the release error for the first planned tag that fails a check.
pub(in crate::cli) fn planned_tag_error<'a>(
    dir: &Path,
    names: impl IntoIterator<Item = &'a str>,
    is_stable: bool,
    creates_tags: bool,
) -> Result<Option<String>, git::GitError> {
    let tags = git::collect_tags(dir)?;
    let ignores_case = creates_tags && git::ignores_letter_case(dir);
    for name in names {
        if creates_tags && !git::is_valid_tag_name(dir, name)? {
            return Ok(Some(format!(
                "'{name}' is not a valid tag name (change the name of the package, \
                 versioning.tag_template or versioning.tag_prefix)"
            )));
        }
        if tags.iter().any(|(_, tag)| tag == name) {
            let advice = if is_stable {
                ""
            } else {
                " (to continue after it, commit this version in the version files first)"
            };
            let message =
                format!("tag '{name}' already exists, so this version is already released{advice}");
            return Ok(Some(message));
        }
        if ignores_case {
            if let Some((_, tag)) = tags
                .iter()
                .find(|(_, tag)| git::case_collision(name, tag) == Some(git::CaseCollision::Name))
            {
                return Ok(Some(format!(
                    "tag '{name}' cannot be created: the tag '{tag}' exists, and this file \
                     system ignores letter case (change the name of the package, \
                     versioning.tag_template or versioning.tag_prefix)"
                )));
            }
            if let Some(message) = git::tag_directory_error(dir, name) {
                return Ok(Some(message));
            }
        }
    }
    Ok(None)
}

/// The content of the changelog in `path`, which is empty if the file does not
/// exist. Reports any other failure and returns the exit code.
pub(super) fn read_changelog(
    opts: &BumpOptions,
    workdir: &Path,
    path: &Path,
) -> Result<String, i32> {
    crate::cli::changelog::existing_changelog(path).map_err(|e| {
        let name = path.strip_prefix(workdir).unwrap_or(path).display();
        machine_or_human_error(
            opts,
            "GITSTD-IO-READ",
            format!("cannot read {name}: {e}"),
            2,
        )
    })
}

/// Report a version file that cannot be read or written, and return the exit code.
pub(super) fn version_file_failure(
    opts: &BumpOptions,
    workdir: &Path,
    failure: &VersionFileFailure,
) -> i32 {
    let code = if failure.is_read() {
        "GITSTD-IO-READ"
    } else {
        "GITSTD-IO-WRITE"
    };
    machine_or_human_error(opts, code, failure.message(workdir), 2)
}

pub(super) fn plan_diverged(opts: &BumpOptions, expected: &str, actual: &str) -> i32 {
    machine_or_human_error(
        opts,
        "GITSTD-BUMP-PLAN-DIVERGED",
        format!("expected plan {expected}, but current inputs produce {actual}"),
        1,
    )
}

pub(super) fn lifecycle_failure(opts: &BumpOptions, hook: &str, exit_code: i32) -> i32 {
    if opts.format == OutputFormat::Json {
        machine_or_human_error(
            opts,
            "GITSTD-LIFECYCLE-HOOK",
            format!("{hook} lifecycle hook failed"),
            2,
        )
    } else {
        exit_code
    }
}
