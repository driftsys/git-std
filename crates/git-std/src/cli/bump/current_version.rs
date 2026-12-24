//! The current version of a project or package that has no release tag.
//!
//! It is the highest semver version in the files that the bump writes, so that
//! the bump does not lower the version in any of them.

use std::path::Path;

use standard_version::{CustomVersionFile, RegexVersionFile};

use crate::config::{PackageConfig, ProjectConfig, find_custom_version_files};
use crate::ecosystem::{CrateVersions, PackageVersions, dry_run_version_files};
use crate::git;

/// The version of a project whose files all get the same version.
pub(super) fn project_version(dir: &Path, config: &ProjectConfig) -> Option<semver::Version> {
    let root = git::workdir(dir).ok()?;
    let custom = find_custom_version_files(&root, &config.version_files);
    highest(&root, &custom, &PackageVersions::default())
}

/// The version of the root in monorepo mode.
pub(super) fn root_version(dir: &Path, config: &ProjectConfig) -> Option<semver::Version> {
    let root = git::workdir(dir).ok()?;
    let custom = find_custom_version_files(&root, &config.version_files);
    highest(&root, &custom, &packages(&root, config))
}

/// The version of `package` in monorepo mode. A crate can inherit it from its
/// workspace.
pub(super) fn package_version(
    root: &Path,
    package: &PackageConfig,
    config: &ProjectConfig,
) -> Option<semver::Version> {
    let dir = root.join(&package.path);
    highest(&dir, &custom_files(&dir, package), &packages(root, config)).or_else(|| {
        let crates = CrateVersions::read(root, std::slice::from_ref(&dir));
        parse(crates.version_in(&dir)?)
    })
}

/// The directories of the packages, and of the crates that have their version
/// from a package.
fn packages(root: &Path, config: &ProjectConfig) -> PackageVersions {
    let all_packages = config.resolved_packages(root);
    let mut packages = PackageVersions::default();
    for package in &all_packages {
        packages.insert(&root.join(&package.path), None);
    }
    for package in &all_packages {
        let dir = root.join(&package.path);
        packages.insert_crates(&dir, &custom_files(&dir, package), None);
    }
    packages
}

fn custom_files(dir: &Path, package: &PackageConfig) -> Vec<CustomVersionFile> {
    find_custom_version_files(dir, package.version_files.as_deref().unwrap_or_default())
}

/// The highest version that a bump of `dir` replaces. It writes the manifest of
/// another package only if `custom` lists it.
fn highest(
    dir: &Path,
    custom: &[CustomVersionFile],
    packages: &PackageVersions,
) -> Option<semver::Version> {
    let detected = dry_run_version_files(dir, &[]).into_iter().filter(|file| {
        let file_dir = file.path.parent().unwrap_or(dir);
        file_dir == dir || !packages.contains(file_dir)
    });
    let custom = custom.iter().filter_map(|file| {
        let content = std::fs::read_to_string(dir.join(&file.path)).ok()?;
        RegexVersionFile::new(file).ok()?.read_version(&content)
    });
    let versions = detected.map(|file| file.old_version).chain(custom);
    versions.filter_map(|version| parse(&version)).max()
}

/// Without build metadata, as in the version that a bump computes.
fn parse(version: &str) -> Option<semver::Version> {
    let mut version = semver::Version::parse(version).ok()?;
    version.build = semver::BuildMetadata::EMPTY;
    Some(version)
}
