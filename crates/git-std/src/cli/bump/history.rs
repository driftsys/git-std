//! Check all selected ranges before planning a release.

use super::BumpOptions;
use super::error::{git_failure, machine_or_human_error};
use super::monorepo_root::root_release;
use super::package_tags::{PackageTags, latest_package_release};
use crate::app::OutputFormat;
use crate::cli::incomplete_history::{CODE, HINT, message};
use crate::config::{PackageConfig, ProjectConfig};
use crate::git::shallow::Shallow;
use crate::ui;
use std::path::Path;

fn boundary(dir: &Path, opts: &BumpOptions) -> Result<Shallow, i32> {
    Shallow::read(dir).map_err(|error| git_failure(opts, error.to_string()))
}

fn check_range(
    shallow: &Shallow,
    dir: &Path,
    opts: &BumpOptions,
    tip: &str,
    filtered: bool,
    oid: Option<&str>,
    tag: impl FnOnce() -> Option<String>,
) -> Result<(), i32> {
    if shallow
        .is_complete(dir, tip, oid.as_slice(), filtered, oid)
        .map_err(|error| git_failure(opts, error.to_string()))?
    {
        return Ok(());
    }
    let code = machine_or_human_error(opts, CODE, message(tag().as_deref()), 1);
    if opts.format != OutputFormat::Json {
        ui::hint(HINT);
    }
    Err(code)
}

pub(super) fn check_project(
    dir: &Path,
    opts: &BumpOptions,
    config: &ProjectConfig,
    tip: &str,
    release: Option<&(String, impl std::fmt::Display)>,
) -> Result<(), i32> {
    let shallow = boundary(dir, opts)?;
    check_range(
        &shallow,
        dir,
        opts,
        tip,
        false,
        release.map(|(oid, _)| oid.as_str()),
        || release.map(|(_, version)| format!("{}{version}", config.versioning.tag_prefix)),
    )
}

pub(super) fn check_monorepo(
    dir: &Path,
    opts: &BumpOptions,
    config: &ProjectConfig,
    head: &str,
    tags: &PackageTags,
    packages: &[&PackageConfig],
) -> Result<Option<(String, String)>, i32> {
    let root = root_release(config, opts, dir)?;
    let shallow = boundary(dir, opts)?;
    if shallow.is_empty() {
        return Ok(root);
    }
    check_range(
        &shallow,
        dir,
        opts,
        head,
        false,
        root.as_ref().map(|(oid, _)| oid.as_str()),
        || {
            root.as_ref()
                .map(|(_, version)| format!("{}{version}", config.versioning.tag_prefix))
        },
    )?;
    for package in packages {
        let (oid, tag) = latest_package_release(tags, config, package).unzip();
        check_range(&shallow, dir, opts, head, true, oid.as_deref(), || tag)?;
    }
    Ok(root)
}
