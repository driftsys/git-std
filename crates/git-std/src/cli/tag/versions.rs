use super::{
    snapshot::{Snapshot, configured_path},
    sources::{self, Refused},
    types::{refuse, require},
};
use crate::config::{ProjectConfig, Scheme, VersionFileConfig};
use crate::ecosystem::PackageVersions;
use anyhow::{Context, Result};
use standard_version::{CustomVersionFile, RegexVersionFile};
use std::path::Path;

pub(super) fn validate_version(
    config: &ProjectConfig,
    scheme: &Scheme,
    version: &str,
) -> Result<()> {
    let valid = if *scheme == Scheme::Calver {
        standard_version::calver::parse::version_matches(&config.versioning.calver_format, version)
            .map_err(|e| refuse(e.to_string()))?
    } else {
        semver::Version::parse(version).is_ok()
    };
    require(valid, format!("invalid release version: {version}"))
}

/// The version of the root in a monorepo release, and its custom version files.
struct RootVersion<'a> {
    version: &'a str,
    custom: Vec<CustomVersionFile>,
}

impl RootVersion<'_> {
    /// Whether a bump of the root changes the version that `engine` reads in the
    /// file `path` with `content`.
    fn overwrites(&self, path: &Path, content: &str, engine: &RegexVersionFile) -> Result<bool> {
        let copy = tempfile::tempdir()?;
        let file = copy.path().join(path);
        std::fs::create_dir_all(file.parent().context("missing source parent")?)?;
        std::fs::write(&file, content)?;
        // Another version that a pattern for this major version still finds.
        let other = format!("{}9", self.version);
        standard_version::update_version_files(copy.path(), &other, &self.custom)
            .map_err(|e| refuse(e.to_string()))?;
        let updated = std::fs::read_to_string(&file)?;
        Ok(engine.read_version(&updated) != engine.read_version(content))
    }
}

/// Check the custom version files of a release entry. A version that the bump of
/// `root_version` overwrites can also be the one of the root. As the bump, skip a
/// missing file and a file in which the pattern finds no version.
fn check_custom(
    root: &Path,
    snapshot: &Snapshot,
    expected: &str,
    configs: &[VersionFileConfig],
    root_version: Option<&RootVersion>,
) -> Result<Vec<CustomVersionFile>> {
    let mut custom = Vec::new();
    let prefix = root
        .strip_prefix(snapshot.path())?
        .to_string_lossy()
        .replace(std::path::MAIN_SEPARATOR, "/");
    for config in configs {
        let entry = sources::of_entry(&prefix, config)?;
        let resolved =
            crate::config::resolve_custom_version_files(root, std::slice::from_ref(config));
        if resolved.is_empty() {
            // A tracked file can match the pattern even when the bump skips it.
            require(
                snapshot
                    .paths()
                    .any(|path| entry.iter().any(|source| source.matches(path))),
                format!("missing version source: {}", config.path),
            )?;
            continue;
        }
        for source in resolved {
            configured_path(
                source
                    .path
                    .to_str()
                    .ok_or_else(|| refuse("non-UTF-8 version source"))?,
            )?;
            let path = root.join(&source.path);
            let name = path.strip_prefix(snapshot.path()).unwrap_or(&path);
            let name = name.to_string_lossy();
            let refused = snapshot.refused(&configured_path(&name)?);
            if let Some(Refused::BehindLink { link, name }) = refused
                && !entry.iter().any(|pattern| pattern.goes_through(link, name))
            {
                continue;
            }
            if let Some(Refused::Always(message)) = refused {
                return Err(refuse(message.clone()));
            }
            let bytes = if let Some(Refused::OtherCase(_, content)) = refused {
                content.clone()
            } else if path.exists() {
                read_source(root, &path, &name)?
            } else {
                continue;
            };
            let engine = RegexVersionFile::new(&source).map_err(|e| refuse(e.to_string()))?;
            // A pattern for several files can also match an image, which the bump
            // skips. In UTF-16, no version is visible, so the bump stops.
            let is_utf16 = bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff]);
            let is_skipped = !is_utf16 && !engine.detect(&String::from_utf8_lossy(&bytes));
            let content = match String::from_utf8(bytes) {
                Ok(content) => content,
                Err(_) if is_skipped => continue,
                Err(_) => return Err(refuse(format!("unreadable configured version: {name}"))),
            };
            let Some(value) = engine.read_version(&content) else {
                continue;
            };
            if let Some(Refused::BehindLink { link, name }) = refused {
                return Err(refuse(format!(
                    "release source is not a regular file: {link}/{name}"
                )));
            }
            if let Some(Refused::WithVersion(message) | Refused::OtherCase(message, _)) = refused {
                return Err(refuse(message.clone()));
            }
            // The bump writes the version of the root last.
            let is_root_version = match root_version {
                Some(root) if value == root.version => {
                    root.overwrites(&source.path, &content, &engine)?
                }
                _ => false,
            };
            require(
                value == expected || is_root_version,
                format!(
                    "configured version mismatch in {name}: expected {expected}, found {value}"
                ),
            )?;
            custom.push(source);
        }
    }
    Ok(custom)
}

/// The content of the custom version file `path`, with the name `name` in the release.
fn read_source(root: &Path, path: &Path, name: &str) -> Result<Vec<u8>> {
    require(path.is_file(), format!("missing version source: {name}"))?;
    require(
        path.canonicalize()?.starts_with(root.canonicalize()?),
        "version source escapes release snapshot",
    )?;
    Ok(std::fs::read(path)?)
}

/// Check a package in the root of the repository, if the root has a version too.
/// The entry of the root checks the files that they share.
pub(super) fn check_in_root(
    root: &Path,
    snapshot: &Snapshot,
    expected: &str,
    root_version: &str,
    configs: &[VersionFileConfig],
    root_configs: &[VersionFileConfig],
) -> Result<String> {
    let root_version = RootVersion {
        version: root_version,
        custom: crate::config::resolve_custom_version_files(root, root_configs),
    };
    let custom = check_custom(root, snapshot, expected, configs, Some(&root_version))?;
    Ok(basis(!custom.is_empty()))
}

/// Check the version sources in `root`. Without `packages`, it is a member of a Cargo
/// workspace, in which a bump writes `Cargo.toml`, the configured files and a `VERSION`
/// file that follows the crate. It leaves a `VERSION` file with another version as it is.
pub(super) fn check(
    root: &Path,
    snapshot: &Snapshot,
    expected: &str,
    configs: &[VersionFileConfig],
    packages: Option<&PackageVersions>,
    is_monorepo: bool,
) -> Result<String> {
    let workspace = snapshot.path();
    let custom = check_custom(root, snapshot, expected, configs, None)?;
    let structural =
        super::manifests::validate(root, workspace, expected, is_monorepo, packages.is_none())?;
    let detected = match packages {
        Some(_) => standard_version::detect_version_files(root, &custom)
            .map_err(|e| refuse(e.to_string()))?,
        None => Vec::new(),
    };
    let is_plain_configured =
        packages.is_some_and(|packages| packages.has_configured_plain_file(root));
    let observed: Vec<_> = detected
        .into_iter()
        .filter(|file| !structural.paths.contains(&file.path))
        // Another check of the entry uses its own pattern.
        .filter(|file| !is_plain_configured || file.path != root.join("VERSION"))
        .collect();
    for file in &observed {
        let version = if file.name == "pubspec.yaml" {
            file.old_version
                .split('+')
                .next()
                .unwrap_or(&file.old_version)
        } else {
            &file.old_version
        };
        require(
            version == expected,
            format!(
                "version mismatch in {}: expected {expected}, found {}",
                file.path
                    .strip_prefix(workspace)
                    .unwrap_or(&file.path)
                    .display(),
                file.old_version
            ),
        )?;
    }
    // In a monorepo, `[workspace.package]` does not have the version of a package
    // in another directory. The entry of the root checks it, if there is one and
    // the root manifest has no version of its own.
    let inherited =
        inherited_cargo_version(root, workspace)?.filter(|_| !is_monorepo || root == workspace);
    if let Some(version) = &inherited {
        require(
            version == expected,
            format!("inherited Cargo version mismatch: expected {expected}, found {version}"),
        )?;
    }
    Ok(basis(
        !observed.is_empty() || inherited.is_some() || structural.has_version || !custom.is_empty(),
    ))
}

fn basis(has_source: bool) -> String {
    let basis = if has_source {
        "manifest"
    } else {
        "release_subject"
    };
    basis.into()
}

fn inherited_cargo_version(root: &Path, workspace: &Path) -> Result<Option<String>> {
    let path = root.join("Cargo.toml");
    if !path.exists() {
        return Ok(None);
    }
    let manifest = std::fs::read_to_string(path)?
        .parse::<toml::Table>()
        .map_err(|e| refuse(e.to_string()))?;
    let version = manifest.get("package").and_then(|p| p.get("version"));
    if version
        .and_then(|v| v.get("workspace"))
        .and_then(toml::Value::as_bool)
        != Some(true)
    {
        return Ok(None);
    }
    let manifest = std::fs::read_to_string(workspace.join("Cargo.toml"))
        .map_err(|e| refuse(e.to_string()))?
        .parse::<toml::Table>()
        .map_err(|e| refuse(e.to_string()))?;
    let version = manifest
        .get("workspace")
        .and_then(|w| w.get("package"))
        .and_then(|p| p.get("version"))
        .and_then(toml::Value::as_str)
        .ok_or_else(|| refuse("missing inherited Cargo workspace version"))?;
    Ok(Some(version.into()))
}
