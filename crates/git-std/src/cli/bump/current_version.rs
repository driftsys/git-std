//! The current version of a project or package.
//!
//! It is the version of its latest release. Without a release tag, it is the
//! highest semver version in the files that the bump writes, so that the bump
//! does not lower the version in any of them.

use std::path::Path;

use standard_version::{CustomVersionFile, DetectedFile, RegexVersionFile};

use crate::config::{PackageConfig, ProjectConfig, Scheme, find_custom_version_files};
use crate::ecosystem::{
    self, CrateVersions, PackageVersions, TrackedNames, VersionFileFailure, dry_run_version_files,
};
use crate::git;

/// The commit and the version of the latest release of this branch, for the
/// project or for the root in monorepo mode (see [`git::retain_releases`]). With
/// calver, the highest semver tag of the repository.
pub(in crate::cli) fn latest_release(
    dir: &Path,
    config: &ProjectConfig,
) -> Result<Option<(String, semver::Version)>, git::GitError> {
    let prefix = &config.versioning.tag_prefix;
    let mut tags = git::collect_tags(dir)?;
    if config.scheme != Scheme::Calver {
        let history = git::tags_in_history(dir)?;
        git::retain_releases(&mut tags, &history, prefix, || {
            if config.monorepo {
                root_version(dir, config)
            } else {
                project_version(dir, config)
            }
        });
    }
    Ok(git::highest_version_tag(&tags, prefix))
}

/// Validate the files written for a project or root release.
pub(in crate::cli) fn check_base_files(
    root: &Path,
    config: &ProjectConfig,
) -> Result<(), VersionFileFailure> {
    if config.monorepo {
        check_release_paths(root, config, &[], true)
    } else {
        check_project_paths(root, config)
    }
}

/// Check that the bump can read the version files of the root and of all packages. A
/// stable bump always writes, so also check that its files are valid before the plan,
/// which can take the current version from them.
pub(in crate::cli) fn check_readable(
    root: &Path,
    config: &ProjectConfig,
    is_stable: bool,
) -> Result<(), VersionFileFailure> {
    check_discovery(root, config)?;
    let custom = find_custom_version_files(root, &config.version_files);
    if is_stable {
        // This bump writes one version into all files.
        let files = project_files(root, config);
        ecosystem::check_readable(root, &custom, &files)?;
        ecosystem::check_syntax(root, &custom, &files)?;
    }
    let packages = written_packages(root, config);
    ecosystem::check_readable(root, &custom, &packages)?;
    if !config.monorepo {
        return Ok(());
    }
    for package in &config.resolved_packages(root) {
        let dir = root.join(&package.path);
        ecosystem::check_readable(&dir, &custom_files(&dir, package), &packages)?;
    }
    Ok(())
}

/// Check that the discovery can read the manifests that decide the packages and their
/// names. Otherwise the bump would release other packages, or a package with another name.
fn check_discovery(root: &Path, config: &ProjectConfig) -> Result<(), VersionFileFailure> {
    config.invalid_manifest(root).map_or(Ok(()), |manifest| {
        Err(VersionFileFailure::read(&manifest.path, manifest.cause))
    })
}

/// Check that no version file of the packages with a new version, in `released`, or
/// of the root, if it gets one, is a symbolic link or is behind one, and that no entry
/// of them names a file with another case than Git. Also check that the TOML and JSON
/// files in which the bump writes these versions are valid.
pub(super) fn check_release_paths(
    root: &Path,
    config: &ProjectConfig,
    released: &[&str],
    is_root_released: bool,
) -> Result<(), VersionFileFailure> {
    check_discovery(root, config)?;
    let tracked = TrackedNames::new(root);
    let packages = written_packages(root, config);
    for package in &config.resolved_packages(root) {
        if released.contains(&package.name.as_str()) {
            let dir = root.join(&package.path);
            let files = custom_files(&dir, package);
            ecosystem::check_release_paths(root, &dir, &files, &packages, &tracked)?;
        }
    }
    if is_root_released {
        let custom = find_custom_version_files(root, &config.version_files);
        ecosystem::check_release_paths(root, root, &custom, &packages, &tracked)?;
    }
    Ok(())
}

/// Like [`packages`], with the `VERSION` files that only an entry in the
/// configuration updates. They still show the current version. Outside monorepo mode,
/// a bump ignores the packages.
pub(in crate::cli) fn written_packages(root: &Path, config: &ProjectConfig) -> PackageVersions {
    let packages = if config.monorepo {
        packages(root, config)
    } else {
        PackageVersions::default()
    };
    with_configured_files(packages, root, config)
}

/// For a bump that writes one version into all files, also in a monorepo: only the
/// `VERSION` files that an entry in the configuration updates.
pub(super) fn project_files(root: &Path, config: &ProjectConfig) -> PackageVersions {
    with_configured_files(PackageVersions::default(), root, config)
}

fn with_configured_files(
    mut packages: PackageVersions,
    root: &Path,
    config: &ProjectConfig,
) -> PackageVersions {
    let root_files = find_custom_version_files(root, &config.version_files);
    packages.insert_configured(root, &root_files);
    if config.monorepo {
        for package in &config.resolved_packages(root) {
            let dir = root.join(&package.path);
            packages.insert_configured(&dir, &custom_files(&dir, package));
        }
    }
    packages
}

/// Like [`check_release_paths`], for a bump that writes one version into all files.
pub(super) fn check_project_paths(
    root: &Path,
    config: &ProjectConfig,
) -> Result<(), VersionFileFailure> {
    let custom = find_custom_version_files(root, &config.version_files);
    let packages = project_files(root, config);
    ecosystem::check_release_paths(root, root, &custom, &packages, &TrackedNames::new(root))
}

/// The version of a project whose files all get the same version.
pub(in crate::cli) fn project_version(
    dir: &Path,
    config: &ProjectConfig,
) -> Option<semver::Version> {
    let root = git::workdir(dir).ok()?;
    let custom = find_custom_version_files(&root, &config.version_files);
    highest(&root, &custom, &project_files(&root, config))
}

/// The version of the root in monorepo mode.
pub(in crate::cli) fn root_version(dir: &Path, config: &ProjectConfig) -> Option<semver::Version> {
    let root = git::workdir(dir).ok()?;
    let custom = find_custom_version_files(&root, &config.version_files);
    highest(&root, &custom, &written_packages(&root, config))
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
        let files = custom_files(&dir, package);
        packages.insert_crates(&dir, &files, None);
    }
    packages
}

fn custom_files(dir: &Path, package: &PackageConfig) -> Vec<CustomVersionFile> {
    find_custom_version_files(dir, package.version_files.as_deref().unwrap_or_default())
}

/// The files with a version that a bump of `dir` writes without an entry in the
/// configuration.
fn built_in_files(dir: &Path, packages: &PackageVersions) -> Vec<DetectedFile> {
    let mut files = dry_run_version_files(dir, &[], packages);
    files.retain(|file| {
        let file_dir = file.path.parent().unwrap_or(dir);
        file_dir == dir || !packages.contains(file_dir)
    });
    files
}

/// Like [`built_in_files`], for the packages in `released`, and for the root if it gets
/// a new version.
pub(super) fn released_files(
    root: &Path,
    config: &ProjectConfig,
    released: &[&str],
    is_root_released: bool,
) -> Vec<DetectedFile> {
    let packages = written_packages(root, config);
    let mut directories = Vec::new();
    for package in &config.resolved_packages(root) {
        if released.contains(&package.name.as_str()) {
            directories.push(root.join(&package.path));
        }
    }
    if is_root_released {
        directories.push(root.to_path_buf());
    }
    let files = directories.iter();
    files
        .flat_map(|dir| built_in_files(dir, &packages))
        .collect()
}

/// The highest version that a bump of `dir` replaces. It writes the manifest of
/// another package only if `custom` lists it.
fn highest(
    dir: &Path,
    custom: &[CustomVersionFile],
    packages: &PackageVersions,
) -> Option<semver::Version> {
    let detected = built_in_files(dir, packages).into_iter();
    let custom = custom.iter().filter_map(|file| {
        let content = std::fs::read_to_string(dir.join(&file.path)).ok()?;
        RegexVersionFile::new(file).ok()?.read_version(&content)
    });
    // Without packages, the bump also writes the second version of the root.
    let shared = packages.is_empty().then(|| shared_version(dir)).flatten();
    let versions = detected.map(|file| file.old_version).chain(custom);
    let versions = versions.chain(shared);
    versions.filter_map(|version| parse(&version)).max()
}

/// `[workspace.package].version` of the manifest in `dir`.
fn shared_version(dir: &Path) -> Option<String> {
    let content = std::fs::read_to_string(dir.join("Cargo.toml")).ok()?;
    let manifest: toml::Table = content.parse().ok()?;
    let version = manifest.get("workspace")?.get("package")?.get("version")?;
    version.as_str().map(str::to_string)
}

/// Without build metadata, as in the version that a bump computes.
fn parse(version: &str) -> Option<semver::Version> {
    let mut version = semver::Version::parse(version).ok()?;
    version.build = semver::BuildMetadata::EMPTY;
    Some(version)
}

/// Check the custom writes of the packages and root that get new versions. Without a current
/// version from a release tag, the version files give it.
pub(super) fn check_pattern_writes(
    root: &Path,
    config: &ProjectConfig,
    versions: &[(&str, Option<&str>, &str)],
    release_of_root: Option<(Option<&str>, &str)>,
) -> Result<(), VersionFileFailure> {
    let packages = written_packages(root, config);
    for package in config.resolved_packages(root) {
        if let Some((_, current, version)) =
            versions.iter().find(|(name, _, _)| *name == package.name)
        {
            let dir = root.join(&package.path);
            let current = current.map(String::from);
            let current =
                current.or_else(|| Some(package_version(root, &package, config)?.to_string()));
            ecosystem::check_pattern_writes(
                &dir,
                &custom_files(&dir, &package),
                &packages,
                current.as_deref(),
                version,
            )?;
        }
    }
    if let Some((current, version)) = release_of_root {
        check_base_pattern_writes(root, config, current, version)?;
    }
    Ok(())
}

/// Check custom writes for a project or root release, but not for `--stable`, which gives
/// the packages of a monorepo a new version too. Without a current version from a
/// release tag, the version files give it.
pub(in crate::cli) fn check_base_pattern_writes(
    root: &Path,
    config: &ProjectConfig,
    current: Option<&str>,
    version: &str,
) -> Result<(), VersionFileFailure> {
    let packages = if config.monorepo {
        written_packages(root, config)
    } else {
        project_files(root, config)
    };
    let files = find_custom_version_files(root, &config.version_files);
    let current = current.map(String::from);
    let current = current.or_else(|| Some(highest(root, &files, &packages)?.to_string()));
    ecosystem::check_pattern_writes(root, &files, &packages, current.as_deref(), version)
}
