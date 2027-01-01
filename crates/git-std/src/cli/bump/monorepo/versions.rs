use super::PackageBumpPlan;
use crate::app::OutputFormat;
use crate::cli::bump::BumpOptions;
use crate::cli::bump::monorepo_root::RootPlan;
use crate::cli::bump::version_files::DEPENDENCIES;
use crate::config::ProjectConfig;
use crate::ecosystem::{
    CrateVersions, LockSyncs, ManifestVersions, PackageVersions, VersionFileFailure,
};
use crate::ui;
use std::path::{Path, PathBuf};

/// Update version files for all packages and the root, and sync lock files.
/// Returns the modified paths and the synced lock files to release.
pub(super) fn write_versions(
    workdir: &Path,
    config: &ProjectConfig,
    opts: &BumpOptions,
    root_plan: &Option<RootPlan>,
    package_plans: &[PackageBumpPlan],
) -> Result<(Vec<PathBuf>, Vec<String>), VersionFileFailure> {
    let mut updated = Vec::new();
    let result = write_version_files(workdir, config, root_plan, package_plans, &mut updated);
    // After a failure too, the packages before the one that failed have the new version.
    if opts.format != OutputFormat::Json {
        print_versions(workdir, &updated);
    }
    let (mut all_modified, mut lock_syncs, crates, manifest_versions) = result?;

    let manifests = crates.update_dependencies()?;
    lock_syncs.add_crates(workdir, &manifests);
    for manifest in manifests {
        let path = workdir.join(&manifest);
        if opts.format != OutputFormat::Json && !all_modified.contains(&path) {
            ui::item(&manifest.display().to_string(), DEPENDENCIES);
        }
        all_modified.push(path);
    }
    lock_syncs.add_node(workdir, &all_modified);

    let synced = lock_syncs.run(workdir);
    manifest_versions.restore()?;
    Ok((all_modified, synced))
}

/// Write the new versions, and add each change to `updated`. Returns the modified paths,
/// the lock files to sync, the crates whose dependency entries need an update, and the
/// versions that each `package.json` must keep.
fn write_version_files(
    workdir: &Path,
    config: &ProjectConfig,
    root_plan: &Option<RootPlan>,
    package_plans: &[PackageBumpPlan],
    updated: &mut Vec<standard_version::UpdateResult>,
) -> Result<(Vec<PathBuf>, LockSyncs, CrateVersions, ManifestVersions), VersionFileFailure> {
    let all_packages = config.resolved_packages(workdir);
    let mut all_modified: Vec<PathBuf> = Vec::new();
    let mut lock_syncs = LockSyncs::default();
    // Directories with version files of the packages.
    let mut package_dirs: Vec<PathBuf> = Vec::new();

    let mut versions = PackageVersions::default();
    for package in &all_packages {
        let plan = package_plans.iter().find(|p| p.name == package.name);
        let new_version = plan.map(|p| p.new_version.as_str());
        versions.insert(&workdir.join(&package.path), new_version);
    }
    let root_files = crate::config::find_custom_version_files(workdir, &config.version_files);
    versions.insert_configured(workdir, &root_files);
    let mut custom_files = std::collections::HashMap::new();
    for package in &all_packages {
        let plan = package_plans.iter().find(|p| p.name == package.name);
        let new_version = plan.map(|p| p.new_version.as_str());
        let dir = workdir.join(&package.path);
        let files = package.version_files.as_deref().unwrap_or_default();
        let files = if plan.is_some() {
            crate::config::resolve_custom_version_files(&dir, files)
        } else {
            crate::config::find_custom_version_files(&dir, files)
        };
        versions.insert_configured(&dir, &files);
        versions.insert_crates(&dir, &files, new_version);
        custom_files.insert(package.name.as_str(), files);
    }

    let all_dirs: Vec<PathBuf> = all_packages.iter().map(|p| workdir.join(&p.path)).collect();
    let crates = CrateVersions::read(workdir, &all_dirs);

    let mut manifest_versions = ManifestVersions::default();
    for dir in &all_dirs {
        manifest_versions.record(dir);
    }
    manifest_versions.record(workdir);

    for plan in package_plans {
        let pkg_dir = workdir.join(&plan.path);

        let custom_files = custom_files.get(plan.name.as_str());
        let bump_result = crate::ecosystem::write_versions(
            &pkg_dir,
            &plan.new_version,
            custom_files.map_or(&[], Vec::as_slice),
            &versions,
            &mut manifest_versions,
        )?;

        manifest_versions.record_written(&bump_result);
        updated.extend(bump_result.update_results.iter().cloned());

        all_modified.extend(bump_result.update_results.iter().map(|r| r.path.clone()));
        all_modified.extend(bump_result.modified_paths);
        let written = bump_result.update_results.iter();
        package_dirs.extend(written.filter_map(|r| Some(r.path.parent()?.to_path_buf())));
        package_dirs.push(pkg_dir);
        lock_syncs.add(&plan.path, bump_result.lock_ecosystems);
    }

    // The lock files in the root can also hold the versions of the packages.
    let used = crate::ecosystem::root_ecosystems_used_in(workdir, &package_dirs);
    lock_syncs.add("", used);

    if let Some(root) = root_plan {
        let custom_files: Vec<standard_version::CustomVersionFile> =
            crate::config::resolve_custom_version_files(workdir, &config.version_files);
        let bump_result = crate::ecosystem::write_versions(
            workdir,
            &root.new_version,
            &custom_files,
            &versions,
            &mut manifest_versions,
        )?;
        manifest_versions.record_written(&bump_result);
        updated.extend(bump_result.update_results.iter().cloned());
        all_modified.extend(bump_result.update_results.iter().map(|r| r.path.clone()));
        all_modified.extend(bump_result.modified_paths);
        lock_syncs.add("", bump_result.lock_ecosystems);
    }

    Ok((all_modified, lock_syncs, crates, manifest_versions))
}

/// Print each file once, with its version before and after the bump. The root and a
/// package in its directory can write the same file.
fn print_versions(workdir: &Path, updated: &[standard_version::UpdateResult]) {
    for (i, first) in updated.iter().enumerate() {
        let is_same = |other: &&standard_version::UpdateResult| other.path == first.path;
        if updated[..i].iter().any(|other| is_same(&other)) {
            continue;
        }
        let last = updated.iter().rfind(is_same).unwrap_or(first);
        let path = first.path.strip_prefix(workdir).unwrap_or(&first.path);
        ui::item(
            &path.display().to_string(),
            &format!("{} \u{2192} {}", first.old_version, last.new_version),
        );
    }
}
