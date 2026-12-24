//! Options that monorepo mode does not support.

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

/// The first of `packages` for which `--release-as` cannot be used, because its
/// version is a date.
pub(super) fn package_without_level<'a>(
    config: &ProjectConfig,
    opts: &BumpOptions,
    packages: &[&'a PackageConfig],
) -> Option<&'a str> {
    opts.release_as.as_ref()?;
    packages
        .iter()
        .find(|package| *package.scheme.as_ref().unwrap_or(&config.scheme) == Scheme::Calver)
        .map(|package| package.name.as_str())
}
