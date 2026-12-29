use super::PackageBumpPlan;
use crate::app::OutputFormat;
use crate::cli::bump::BumpOptions;
use crate::cli::bump::error::{machine_or_human_error, read_changelog};
use crate::cli::bump::monorepo_root::RootPlan;
use crate::cli::bump::package_tags::build_tag_name;
use crate::config::{PackageConfig, ProjectConfig};
use crate::ui;
use std::path::{Path, PathBuf};

/// Generate per-package and root changelogs. Returns additional modified paths,
/// or an exit code on failure.
pub(super) fn write_changelogs(
    workdir: &Path,
    config: &ProjectConfig,
    changelog_config: &standard_changelog::ChangelogConfig,
    host: &standard_changelog::RepoHost,
    root_plan: &Option<RootPlan>,
    package_plans: &[PackageBumpPlan],
    opts: &BumpOptions,
) -> Result<Vec<PathBuf>, i32> {
    let all_packages = config.resolved_packages(workdir);
    let pkg_configs: std::collections::HashMap<&str, &PackageConfig> =
        all_packages.iter().map(|p| (p.name.as_str(), p)).collect();
    let mut paths = Vec::new();
    let mut written = Vec::new();
    let versioning = &config.versioning;

    for plan in package_plans {
        let dir = workdir.join(&plan.path);
        // The section of the root has the commits of this package too.
        let is_in_root = dir == workdir;
        if is_in_root && root_plan.is_some() {
            continue;
        }
        let pkg_changelog_path = dir.join("CHANGELOG.md");

        let pkg_cl_override = pkg_configs
            .get(plan.name.as_str())
            .and_then(|pc| pc.changelog.as_ref());
        let pkg_cl_config = config.to_package_changelog_config(pkg_cl_override);

        let prev_tag = plan.prev_version.as_ref();
        let prev_tag =
            prev_tag.map(|version| build_tag_name(&versioning.tag_template, &plan.name, version));
        let release = crate::cli::bump::release_section::build_version_release(
            &plan.raw_commits,
            // In the file of the root, a plain version is one of the root.
            if is_in_root {
                &plan.tag_name
            } else {
                &plan.new_version
            },
            prev_tag.as_deref().map(|tag| (tag, plan.tag_name.as_str())),
            &pkg_cl_config,
        );
        let existing = read_changelog(opts, workdir, &pkg_changelog_path)?;
        let output = standard_changelog::prepend_release(&existing, &release, &pkg_cl_config, host);
        write_changelog(workdir, &pkg_changelog_path, &output, opts)?;
        written.push(&plan.tag_name);
        paths.push(pkg_changelog_path);
    }

    if let Some(root) = root_plan {
        let root_changelog_path = workdir.join("CHANGELOG.md");
        let prev_tag = root.prev_version.as_ref();
        let prev_tag = prev_tag.map(|version| format!("{}{version}", versioning.tag_prefix));
        let release = crate::cli::bump::release_section::build_version_release(
            &root.raw_commits,
            &root.new_version,
            prev_tag.as_deref().map(|tag| (tag, root.tag.as_str())),
            changelog_config,
        );
        let existing = read_changelog(opts, workdir, &root_changelog_path)?;
        let output =
            standard_changelog::prepend_release(&existing, &release, changelog_config, host);
        write_changelog(workdir, &root_changelog_path, &output, opts)?;
        written.push(&root.tag);
        paths.push(root_changelog_path);
    }

    if opts.format != OutputFormat::Json {
        ui::blank();
        ui::info("Changelog:");
        for (path, tag) in paths.iter().zip(written) {
            let path = path.strip_prefix(workdir).unwrap_or(path);
            ui::item(
                &path.display().to_string(),
                &format!("prepended {tag} section"),
            );
        }
    }

    Ok(paths)
}

fn write_changelog(
    workdir: &Path,
    path: &Path,
    content: &str,
    opts: &BumpOptions,
) -> Result<(), i32> {
    std::fs::write(path, content).map_err(|e| {
        let name = path.strip_prefix(workdir).unwrap_or(path).display();
        let message = format!("cannot write {name}: {e}");
        machine_or_human_error(opts, "GITSTD-IO-WRITE", message, 2)
    })
}
