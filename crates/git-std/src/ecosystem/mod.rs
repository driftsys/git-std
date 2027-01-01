//! Ecosystem abstraction for version bumping.
//!
//! Each supported ecosystem implements the [`Ecosystem`] trait, providing
//! version-file writing (CLI-first with native fallback) and lock-file
//! synchronisation (always delegated to the ecosystem tool).

pub mod cmd;
mod deno;
mod detected;
mod file_io;
mod flutter;
mod gradle;
mod lock_sync;
mod manifest_versions;
mod member_deps;
mod members;
mod node;
mod packages;
mod plain;
mod project;
mod python;
mod readable;
mod requirements;
mod root_manifest;
mod rust;
mod syntax;
mod tool_results;
mod tracked_names;

pub(crate) use detected::built_in_version;
pub use detected::dry_run_version_files;
pub use file_io::VersionFileFailure;
pub(crate) use lock_sync::{LockSyncs, nested_lock_files, root_ecosystems_used_in};
pub(crate) use manifest_versions::ManifestVersions;
pub(crate) use member_deps::CrateVersions;
pub(crate) use members::member_manifests;
pub(crate) use packages::PackageVersions;
pub(crate) use readable::{
    check_pattern_writes, check_readable, check_release_paths, check_versions_kept,
};
pub(crate) use root_manifest::RootManifest;
pub(crate) use rust::is_private;
pub(crate) use syntax::check_syntax;
pub(crate) use tracked_names::TrackedNames;

use std::path::{Path, PathBuf};

use standard_version::{
    CustomVersionFile, PlainVersionFile, RegexVersionFile, UpdateResult, VersionFile,
};

use crate::ui;

// ---------------------------------------------------------------------------
// Trait and outcome types
// ---------------------------------------------------------------------------

/// An ecosystem that git-std knows how to manage during version bumps.
pub trait Ecosystem {
    /// Human-readable name (e.g. `"rust"`, `"node"`).
    fn name(&self) -> &'static str;

    /// Check whether this ecosystem is present at `root`.
    fn detect(&self, root: &Path) -> bool;

    /// Version file name(s) this ecosystem owns.
    fn version_files(&self) -> &[&str];

    /// Write `new_version` into this ecosystem's version file(s).
    ///
    /// Implementations should try an ecosystem CLI tool first if one exists,
    /// then fall back to native string manipulation via [`native_write`].
    fn write_version(
        &self,
        root: &Path,
        new_version: &str,
    ) -> Result<WriteOutcome, VersionFileFailure>;

    /// Write the version of the manifest in `root`, and leave the manifests of
    /// `packages` in other directories alone.
    fn write_root_version(
        &self,
        root: &Path,
        new_version: &str,
        _packages: &PackageVersions,
    ) -> Result<WriteOutcome, VersionFileFailure> {
        self.write_version(root, new_version)
    }

    /// Regenerate lock file(s) after a version change.
    fn sync_lock(&self, root: &Path) -> Vec<SyncOutcome>;

    /// The lock files that a sync in `root` can update (for dry-run display). They do not
    /// have to exist.
    fn lock_files(&self, _root: &Path) -> Vec<&'static str> {
        Vec::new()
    }

    /// Return the version-file engine used for read-only detection.
    ///
    /// Used by [`dry_run_version_files`] to detect existing versions without
    /// writing. Ecosystems that own a `standard_version::VersionFile` engine
    /// should return it here.
    fn version_file_engine(&self) -> Option<Box<dyn VersionFile>> {
        None
    }

    /// The engines for read-only detection, each for its own file names.
    fn version_file_engines(&self) -> Vec<Box<dyn VersionFile>> {
        self.version_file_engine().into_iter().collect()
    }
}

/// Outcome of a version-write operation.
pub enum WriteOutcome {
    /// An ecosystem CLI tool wrote the version; these files were modified.
    CliModified { files: Vec<PathBuf> },
    /// Fell back to native string manipulation. `results` is empty if nothing
    /// changed here because only the packages of a monorepo have a version.
    Fallback { results: Vec<UpdateResult> },
    /// This ecosystem's version file was not present.
    NotDetected,
}

/// Outcome of a single lock-sync operation.
pub enum SyncOutcome {
    /// Lock file successfully regenerated.
    Synced { lock_file: String },
    /// Tool not on PATH — includes hint command for the user.
    ToolMissing {
        lock_file: String,
        tool: String,
        hint: String,
    },
    /// Tool ran but exited non-zero.
    Failed { lock_file: String, exit_code: i32 },
    /// No lock file exists for this ecosystem.
    NoLockFile,
}

/// Aggregate result of the ecosystem bump orchestration.
pub struct BumpResult {
    /// Version file update results (for display and JSON output).
    pub update_results: Vec<UpdateResult>,
    /// All file paths modified during version writing (for staging).
    pub modified_paths: Vec<PathBuf>,
    /// Names of the ecosystems whose lock files now need a sync.
    pub lock_ecosystems: Vec<&'static str>,
}

// ---------------------------------------------------------------------------
// Native write helper
// ---------------------------------------------------------------------------

/// Write a version using a `standard_version::VersionFile` engine (string
/// manipulation). This is the fallback path used when no ecosystem CLI tool
/// is available.
pub fn native_write(
    root: &Path,
    engine: &dyn VersionFile,
    new_version: &str,
) -> Result<WriteOutcome, VersionFileFailure> {
    let mut results = Vec::new();

    for filename in engine.filenames() {
        let path = root.join(filename);
        if !path.exists() {
            continue;
        }

        let Some(content) = file_io::read_candidate(&path, engine)? else {
            continue;
        };

        if !engine.detect(&content) {
            continue;
        }

        let old_version = match engine.read_version(&content) {
            Some(v) => v,
            None => continue,
        };

        let updated = match engine.write_version(&content, new_version) {
            Ok(u) => u,
            Err(e) => {
                ui::warning(&format!("{}: {e}", path.display()));
                continue;
            }
        };

        let extra = engine.extra_info(&content, &updated);
        let actual_new_version = engine
            .read_version(&updated)
            .unwrap_or_else(|| new_version.to_string());

        file_io::write(&path, &updated)?;

        results.push(UpdateResult {
            path,
            name: engine.name().to_string(),
            old_version,
            new_version: actual_new_version,
            extra,
        });
    }

    Ok(if results.is_empty() {
        WriteOutcome::NotDetected
    } else {
        WriteOutcome::Fallback { results }
    })
}

// ---------------------------------------------------------------------------
// Sync helper
// ---------------------------------------------------------------------------

/// Try to sync a single lock file using an ecosystem tool.
pub fn try_sync(root: &Path, lock_file: &str, tool: &str, args: &[&str]) -> SyncOutcome {
    if !root.join(lock_file).exists() {
        return SyncOutcome::NoLockFile;
    }

    let hint = format!("{tool} {}", args.join(" "));

    match cmd::run_tool(root, tool, args) {
        Err(_) => SyncOutcome::ToolMissing {
            lock_file: lock_file.to_string(),
            tool: tool.to_string(),
            hint,
        },
        Ok(status) if status.success() => SyncOutcome::Synced {
            lock_file: lock_file.to_string(),
        },
        Ok(status) => SyncOutcome::Failed {
            lock_file: lock_file.to_string(),
            exit_code: status.code().unwrap_or(-1),
        },
    }
}

// ---------------------------------------------------------------------------
// Registry
// ---------------------------------------------------------------------------

/// Whether `name` is the name of a version file that git-std finds without configuration.
pub(crate) fn is_version_file(name: &str) -> bool {
    let ecosystems = all_ecosystems();
    ecosystems
        .iter()
        .any(|eco| eco.version_files().contains(&name))
}

/// Return all known ecosystems in detection priority order.
fn all_ecosystems() -> Vec<Box<dyn Ecosystem>> {
    vec![
        Box::new(rust::Rust),
        Box::new(node::Node),
        Box::new(deno::Deno),
        Box::new(python::Python),
        Box::new(flutter::Flutter),
        Box::new(gradle::Gradle),
        Box::new(project::Project),
        Box::new(plain::Plain),
    ]
}

// ---------------------------------------------------------------------------
// Orchestrator
// ---------------------------------------------------------------------------

/// Write the new version of a version bump.
///
/// 1. Detect which ecosystems are present.
/// 2. Write versions (CLI-first, fallback to string manipulation).
/// 3. Process custom `[[version_files]]` via regex engine.
///
/// The caller syncs the lock files with [`LockSyncs`], after
/// all versions are written.
///
/// A repository can use more than one ecosystem. Each of them gets the version.
///
/// Stops at the first version file that cannot be written. A Poetry project whose
/// version is in no written file is an error after all other files are written.
///
/// `packages` lists the packages of a monorepo and the crates that have their
/// version from a package. The ecosystems do not write `new_version` into their
/// manifests, except the one in `root`.
pub(crate) fn write_versions(
    root: &Path,
    new_version: &str,
    custom_files: &[CustomVersionFile],
    packages: &PackageVersions,
    manifests: &mut ManifestVersions,
) -> Result<BumpResult, VersionFileFailure> {
    // The other updates change the versions that this compares.
    let plain_directories = plain::directories(root, custom_files, packages);
    let ecosystems = all_ecosystems();
    let mut update_results: Vec<UpdateResult> = Vec::new();
    let mut modified_paths: Vec<PathBuf> = Vec::new();
    let mut lock_ecosystems: Vec<&'static str> = Vec::new();
    let mut tool_written: Vec<PathBuf> = Vec::new();

    for eco in &ecosystems {
        if eco.name() == "plain" {
            continue;
        }
        if !eco.detect(root) {
            continue;
        }

        // Write version.
        let before = tool_results::versions_in(eco.as_ref(), root);
        let version_updated = match eco.write_root_version(root, new_version, packages)? {
            WriteOutcome::CliModified { files } => {
                update_results.extend(tool_results::results(eco.as_ref(), &before, &files));
                tool_written.extend(files.iter().cloned());
                modified_paths.extend(files);
                true
            }
            WriteOutcome::Fallback { mut results } => {
                // A tool can write the version in another form, or write it and then fail.
                // The built-in update then finds a version that is not the one from before.
                // A file that was not read before is not a file of a tool.
                let by_tool = results.iter().filter(|result| {
                    let is_changed = |(path, version): &(PathBuf, String)| {
                        *path == result.path && *version != result.old_version
                    };
                    before.iter().any(is_changed)
                });
                tool_written.extend(by_tool.map(|result| result.path.clone()));
                tool_results::keep_old_versions(&before, &mut results);
                for r in &results {
                    modified_paths.push(r.path.clone());
                }
                update_results.extend(results);
                true
            }
            WriteOutcome::NotDetected => false,
        };

        // Only sync lock files if version was actually updated, or if packages
        // of a monorepo can have new versions.
        if !version_updated {
            continue;
        }

        lock_ecosystems.push(eco.name());
    }

    // The workspace members can have a `VERSION` file too.
    for dir in plain_directories {
        if let WriteOutcome::Fallback { results } =
            native_write(&dir, &PlainVersionFile, new_version)?
        {
            modified_paths.extend(results.iter().map(|result| result.path.clone()));
            update_results.extend(results);
        }
    }

    manifests.record_only(root)?;
    let custom_count_before = update_results.len();

    // Process custom [[version_files]] via regex engine.
    process_custom_files(
        root,
        new_version,
        custom_files,
        &mut update_results,
        &mut modified_paths,
    )?;
    python::check_poetry_version(root, &modified_paths)?;

    // Custom files can belong to any detected ecosystem (e.g. the manifest of a
    // workspace member), so all of their lock files need a sync.
    if update_results.len() > custom_count_before {
        lock_ecosystems = ecosystems
            .iter()
            .filter(|eco| eco.detect(root))
            .map(|eco| eco.name())
            .collect();
    }

    tool_results::name_once(&mut update_results, &tool_written);

    Ok(BumpResult {
        update_results,
        modified_paths,
        lock_ecosystems,
    })
}

/// Return the lock file names in `root` that the plan of a bump names.
///
/// Only returns names for lock files that exist on disk, filtered through
/// the ecosystem detection layer. A `package.json` without a version has no
/// lock file to sync, unless an entry in `custom_files` changes a file.
pub fn dry_run_lock_file_names(root: &Path, custom_files: &[CustomVersionFile]) -> Vec<String> {
    let ecosystems = all_ecosystems();
    let mut names = Vec::new();
    let has_entry_update = custom_files
        .iter()
        .any(|file| plain::matches(&root.join(&file.path), file));
    for eco in &ecosystems {
        let is_unchanged =
            eco.name() == "node" && !has_entry_update && node::has_manifest_without_version(root);
        if !eco.detect(root) || is_unchanged {
            continue;
        }
        for lock_file in eco.lock_files(root) {
            if root.join(lock_file).exists() {
                names.push(lock_file.to_string());
            }
        }
    }
    names
}

// ---------------------------------------------------------------------------
// Custom version files
// ---------------------------------------------------------------------------

fn process_custom_files(
    root: &Path,
    new_version: &str,
    custom_files: &[CustomVersionFile],
    results: &mut Vec<UpdateResult>,
    paths: &mut Vec<PathBuf>,
) -> Result<(), VersionFileFailure> {
    for cf in custom_files {
        // The bump checked all patterns before.
        let Ok(engine) = RegexVersionFile::new(cf) else {
            continue;
        };

        let path = root.join(engine.path());
        if !path.exists() {
            ui::warning(&format!("{}: file not found", path.display()));
            continue;
        }

        let Some(content) = readable::read_custom(&path, cf)? else {
            ui::warning(&format!("{}: not a text file", path.display()));
            continue;
        };

        if !engine.detect(&content) {
            ui::warning(&format!(
                "{}: pattern did not match file content",
                path.display()
            ));
            continue;
        }

        let old_version = match engine.read_version(&content) {
            Some(v) => v,
            None => {
                ui::warning(&format!(
                    "{}: could not extract version from matched content",
                    path.display()
                ));
                continue;
            }
        };

        let updated = match engine.write_version(&content, new_version) {
            Ok(u) => u,
            Err(e) => {
                ui::warning(&format!("{}: {e}", path.display()));
                continue;
            }
        };

        let actual_new_version = engine
            .read_version(&updated)
            .unwrap_or_else(|| new_version.to_string());

        engine
            .check_write(&content, None, new_version)
            .map_err(|error| VersionFileFailure::update(&path, &error.to_string()))?;
        file_io::write(&path, &updated)?;

        paths.push(path.clone());
        // Another update already wrote the version of this file.
        if updated == content && results.iter().any(|result| result.path == path) {
            continue;
        }
        results.push(UpdateResult {
            path,
            name: engine.name(),
            old_version,
            new_version: actual_new_version,
            extra: None,
        });
    }
    Ok(())
}
