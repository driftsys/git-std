//! The checks that a bump can read and update the version files, before it changes any file.

use std::path::Path;

use standard_version::{CargoVersionFile, CustomVersionFile, DetectedFile, RegexVersionFile};

use super::members::member_manifests;
use super::rust::{is_private, package_field};
use super::syntax::{check_syntax, is_ignored};
use super::{
    PackageVersions, TrackedNames, VersionFileFailure, all_ecosystems, built_in_version,
    dry_run_version_files, file_io, plain,
};

/// Check that no file in which the bump of `root` writes the version is a symbolic
/// link, or is behind one in `repository`, and that Git tracks no file of an entry only
/// with another case. The bump does not write the manifest of another package. Also
/// check that the TOML and JSON files that the built-in updates, npm, yarn or poetry
/// write are valid.
pub(crate) fn check_release_paths(
    repository: &Path,
    root: &Path,
    custom_files: &[CustomVersionFile],
    packages: &PackageVersions,
    tracked: &TrackedNames,
) -> Result<(), VersionFileFailure> {
    for file in dry_run_version_files(root, custom_files, packages) {
        // #771: only the version of a dependency can change in this Cargo manifest.
        if file.old_version.is_empty() && file.path.ends_with("Cargo.toml") {
            continue;
        }
        let dir = file.path.parent().unwrap_or(root);
        let is_custom = custom_files
            .iter()
            .any(|custom| root.join(&custom.path) == file.path);
        if dir == root || is_custom || !packages.contains(dir) {
            file_io::refuse_link(repository, &file.path)?;
        }
    }
    for file in custom_files {
        let path = root.join(&file.path);
        if finds_version(&path, file) {
            tracked.refuse_other_case(root, &path)?;
        }
    }
    check_syntax(root, custom_files, packages)
}

/// Check that each of `files`, which had a version before the `pre-bump` hook, still has
/// one. The hook can remove a file, or let a crate inherit its version.
pub(crate) fn check_versions_kept(files: &[DetectedFile]) -> Result<(), VersionFileFailure> {
    for file in files.iter().filter(|file| !file.old_version.is_empty()) {
        let Ok(content) = std::fs::read_to_string(&file.path) else {
            continue;
        };
        if built_in_version(&file.path, &content).is_none()
            && package_field(&content, "version").is_none()
            && !is_ignored(&file.path)
        {
            let cause = "the pre-bump hook removed its version";
            return Err(VersionFileFailure::other(file.path.clone(), cause));
        }
    }
    Ok(())
}

/// Whether the pattern of `file` finds a version in `path`.
fn finds_version(path: &Path, file: &CustomVersionFile) -> bool {
    let Ok(content) = std::fs::read_to_string(path) else {
        return false;
    };
    RegexVersionFile::new(file).is_ok_and(|engine| engine.read_version(&content).is_some())
}

/// Check that the bump can read each file in `root` that can have a version.
pub(crate) fn check_readable(
    root: &Path,
    custom_files: &[CustomVersionFile],
    packages: &PackageVersions,
) -> Result<(), VersionFileFailure> {
    for eco in &all_ecosystems() {
        if eco.name() == "plain" || !eco.detect(root) {
            continue;
        }
        for engine in eco.version_file_engines() {
            for path in engine.filenames().iter().map(|name| root.join(name)) {
                if path.exists() {
                    let content = file_io::read_candidate(&path, engine.as_ref())?;
                    // The bump also checks the version of a project that uses Poetry.
                    if content.is_none()
                        && eco.name() == "python"
                        && root.join("poetry.lock").exists()
                    {
                        file_io::read(&path)?;
                    }
                }
            }
        }
        if eco.name() == "rust" {
            check_members(root)?;
        }
    }
    for dir in plain::directories(root, custom_files, packages) {
        file_io::read(&dir.join("VERSION"))?;
    }
    for file in custom_files {
        let path = root.join(&file.path);
        if path.exists() {
            read_custom(&path, file)?;
        }
    }
    Ok(())
}

/// Check that the bump can read the manifests of the workspace members. The one of a
/// crate with `publish = false` can have any encoding.
fn check_members(root: &Path) -> Result<(), VersionFileFailure> {
    let path = root.join("Cargo.toml");
    if file_io::read_candidate(&path, &CargoVersionFile)?.is_none() {
        // Without its members, a workspace would get no version.
        let bytes = std::fs::read(&path).unwrap_or_default();
        let is_workspace = String::from_utf8_lossy(&bytes).contains("[workspace");
        return if is_workspace {
            file_io::read(&path).map(drop)
        } else {
            Ok(())
        };
    }
    let workspace = std::fs::read_to_string(&path).unwrap_or_default();
    for path in member_manifests(root) {
        read_member(&path, &workspace)?;
    }
    Ok(())
}

/// A file with an entry in `version_files`. `None` if it is not valid UTF-8 and has no
/// version: a pattern for several files can also match an image.
pub(super) fn read_custom(
    path: &Path,
    file: &CustomVersionFile,
) -> Result<Option<String>, VersionFileFailure> {
    match RegexVersionFile::new(file) {
        Ok(engine) => file_io::read_if(path, |content| engine.detect(content)),
        Err(_) => file_io::read(path).map(Some),
    }
}

/// The manifest of a workspace member. `None` if it is not valid UTF-8 and gets no
/// version from the bump of the workspace with the manifest `workspace`.
pub(super) fn read_member(
    path: &Path,
    workspace: &str,
) -> Result<Option<String>, VersionFileFailure> {
    let is_private = std::fs::read(path)
        .is_ok_and(|bytes| is_private(&String::from_utf8_lossy(&bytes), workspace));
    if is_private {
        return Ok(std::fs::read_to_string(path).ok());
    }
    file_io::read_candidate(path, &CargoVersionFile)
}

/// Check the custom writes in configuration order before changing files.
pub(crate) fn check_pattern_writes(
    root: &Path,
    custom_files: &[CustomVersionFile],
    packages: &PackageVersions,
    current_version: Option<&str>,
    new_version: &str,
) -> Result<(), VersionFileFailure> {
    let built_in: std::collections::HashSet<_> = dry_run_version_files(root, &[], packages)
        .into_iter()
        .filter(|file| {
            let dir = file.path.parent().unwrap_or(root);
            dir == root || !packages.contains(dir)
        })
        .map(|file| super::packages::canonical(&file.path))
        .collect();
    let mut updated_files = std::collections::HashMap::new();
    for file in custom_files {
        let path = root.join(&file.path);
        let canonical = super::packages::canonical(&path);
        if !path.ends_with("VERSION") && built_in.contains(&canonical) {
            continue;
        }
        let Ok(content) = updated_files
            .remove(&canonical)
            .map_or_else(|| std::fs::read_to_string(&path), Ok)
        else {
            continue;
        };
        let Ok(engine) = RegexVersionFile::new(file) else {
            continue;
        };
        engine
            .check_write(&content, current_version, new_version)
            .map_err(|error| VersionFileFailure::update(&path, &error.to_string()))?;
        let updated = engine
            .write_version(&content, new_version)
            .unwrap_or(content);
        updated_files.insert(canonical, updated);
    }
    Ok(())
}

#[cfg(test)]
mod pattern_tests {
    use super::*;

    fn entry(path: &str, pattern: &str) -> CustomVersionFile {
        CustomVersionFile {
            path: path.into(),
            pattern: pattern.into(),
        }
    }

    #[test]
    fn entries_use_previous_content() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("meta.txt"), "version: 0").unwrap();
        let entries = [
            entry("meta.txt", r"version: (.*)"),
            entry("meta.txt", r"version: \d\.(.*?)"),
        ];
        assert!(
            check_pattern_writes(
                dir.path(),
                &entries,
                &PackageVersions::default(),
                Some("1.0.0"),
                "1.1.0"
            )
            .is_err()
        );
    }

    #[test]
    fn only_written_manifests_are_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for (path, content) in [
            ("package.json", r#"{"version":"1.0.0"}"#),
            ("web/package.json", r#"{"version":"1.0.0"}"#),
            ("plugin/gradle.properties", "version=1.0.0"),
            ("VERSION", "1.0.0"),
            ("Cargo.toml", "[workspace]\nmembers = ['public', 'private']"),
            (
                "public/Cargo.toml",
                "[package]\nname = 'public'\nversion = '1.0.0'",
            ),
            (
                "private/Cargo.toml",
                "[package]\nname = 'private'\nversion = '1.0.0'\npublish = false",
            ),
        ] {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, content).unwrap();
        }
        for (path, skipped) in [
            ("package.json", true),
            ("./package.json", true),
            ("web/package.json", false),
            ("plugin/gradle.properties", false),
            ("public/Cargo.toml", true),
            ("private/Cargo.toml", false),
            ("VERSION", false),
        ] {
            assert_eq!(
                check_pattern_writes(
                    root,
                    &[entry(path, r"(\d+)")],
                    &PackageVersions::default(),
                    Some("1.0.0"),
                    "1.1.0"
                )
                .is_ok(),
                skipped,
                "{path}"
            );
        }
    }

    #[test]
    fn missing_file_is_skipped() {
        let dir = tempfile::tempdir().unwrap();
        assert!(
            check_pattern_writes(
                dir.path(),
                &[entry("missing", "(.*?)")],
                &PackageVersions::default(),
                Some("1.0.0"),
                "1.1.0"
            )
            .is_ok()
        );
    }
}
