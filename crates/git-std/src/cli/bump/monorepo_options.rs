//! Options that monorepo mode does not support.

use standard_version::BumpLevel;

use crate::config::{PackageConfig, ProjectConfig, Scheme};

use super::BumpOptions;
use super::plan::parse_release_level;

/// The reason why monorepo mode cannot run with these options, if there is one.
pub(super) fn unsupported_option(opts: &BumpOptions) -> Option<&'static str> {
    let release_level = opts.release_as.as_deref().map(parse_release_level);
    if opts.prerelease.is_some() {
        Some("--prerelease is not supported when monorepo = true")
    } else if opts.first_release {
        Some("--first-release is not supported when monorepo = true")
    } else if opts.first_major_release {
        Some("--first-major-release is not supported when monorepo = true")
    } else if release_level == Some(None) {
        Some("--release-as supports only patch, minor or major when monorepo = true")
    } else if release_level.is_some() && opts.packages.is_empty() {
        Some("--release-as needs --package <name> when monorepo = true")
    } else {
        None
    }
}

/// The reason why the scheme of one of `packages` does not allow the level of
/// `--release-as`, if there is one.
pub(super) fn refused_level(
    config: &ProjectConfig,
    opts: &BumpOptions,
    packages: &[&PackageConfig],
) -> Option<String> {
    let level = parse_release_level(opts.release_as.as_deref()?)?;
    packages.iter().find_map(|package| {
        let (levels, scheme) = match package.scheme.as_ref().unwrap_or(&config.scheme) {
            Scheme::Calver => ("patch/minor/major", "calver"),
            Scheme::Patch if level != BumpLevel::Patch => ("minor/major", "patch"),
            _ => return None,
        };
        let name = &package.name;
        Some(format!(
            "--release-as {levels} is not supported for '{name}' with scheme = \"{scheme}\""
        ))
    })
}
