//! The changelogs of the packages in a monorepo.

use standard_changelog::{ChangelogConfig, RepoHost};

use crate::config::ProjectConfig;
use crate::git;
use crate::ui;

use super::releases::build_release_from_commits;
use super::{ChangelogOptions, DEFAULT_FILE, existing_or_error, run_full};

/// Generate changelog for a single package using path-filtered commits and the
/// changelog settings of the package.
pub(super) fn run_package_changelog(
    dir: &std::path::Path,
    project_config: &ProjectConfig,
    host: &RepoHost,
    opts: &ChangelogOptions,
    pkg_name: &str,
) -> i32 {
    let workdir = match git::workdir(dir) {
        Ok(w) => w,
        Err(_) => {
            ui::error("bare repository not supported");
            return 1;
        }
    };

    let packages = project_config.resolved_packages(&workdir);
    let pkg = match packages.iter().find(|p| p.name == pkg_name) {
        Some(p) => p,
        None => {
            ui::error(&format!("unknown package: {pkg_name}"));
            return 1;
        }
    };
    let config = &project_config.to_package_changelog_config(pkg.changelog.as_ref());

    let head_oid = match git::head_oid(dir) {
        Ok(oid) => oid,
        Err(e) => {
            ui::error(&format!("cannot resolve HEAD: {e}"));
            return 1;
        }
    };

    // Find latest per-package tag.
    let tag_template = &opts.tag_template;
    let prefix = tag_template
        .replace("{name}", pkg_name)
        .replace("{version}", "");

    let tags = match git::collect_commit_tags(dir) {
        Ok(t) => t,
        Err(e) => {
            ui::error(&e.to_string());
            return 1;
        }
    };

    let latest_tag: Option<(String, String)> = tags
        .iter()
        .filter(|(_, name)| name.starts_with(&prefix))
        .max_by_key(|(_, name)| {
            name.strip_prefix(&prefix)
                .and_then(|v| semver::Version::parse(v).ok())
        })
        .map(|(oid, name)| (oid.clone(), name.clone()));

    let tag_oid = latest_tag.as_ref().map(|(oid, _)| oid.as_str());
    // The path of the package is relative to the root of the work tree.
    let commits = match git::walk_commits_for_path(&workdir, &head_oid, tag_oid, &[&pkg.path]) {
        Ok(c) => c,
        Err(e) => {
            ui::error(&format!("cannot walk commits: {e}"));
            return 1;
        }
    };

    if commits.is_empty() {
        ui::print(&format!("no unreleased changes found for {pkg_name}"));
        return 0;
    }

    let prev_tag_name = latest_tag.as_ref().map(|(_, name)| name.as_str());
    let release = match build_release_from_commits(&commits, "Unreleased", prev_tag_name, config) {
        Some(mut r) => {
            if let Ok(date) = git::commit_date(dir, &head_oid) {
                r.date = date;
            }
            r
        }
        None => {
            ui::print(&format!("no conventional commits found for {pkg_name}"));
            return 0;
        }
    };

    let Some(filename) = &opts.write else {
        let section = standard_changelog::render_version(&release, config, host);
        print!("{section}");
        return 0;
    };

    let filename = filename.as_deref().unwrap_or(DEFAULT_FILE);
    let output_path = workdir.join(&pkg.path).join(filename);
    let name = output_path.strip_prefix(&workdir).unwrap_or(&output_path);
    let Some(existing) = existing_or_error(&output_path, &name.display().to_string()) else {
        return 1;
    };
    let output = standard_changelog::prepend_release(&existing, &release, config, host);

    if let Err(e) = std::fs::write(&output_path, &output) {
        ui::error(&format!("cannot write {}: {e}", output_path.display()));
        return 1;
    }
    ui::info(&format!("wrote {}", output_path.display()));
    0
}

/// Full monorepo changelog: regenerate the root changelog and add the unreleased
/// changes to the changelog of each package.
pub(super) fn run_full_monorepo(
    dir: &std::path::Path,
    project_config: &ProjectConfig,
    config: &ChangelogConfig,
    host: &RepoHost,
    opts: &ChangelogOptions,
) -> i32 {
    let workdir = match git::workdir(dir) {
        Ok(w) => w,
        Err(_) => {
            ui::error("bare repository not supported");
            return 1;
        }
    };

    let packages = project_config.resolved_packages(&workdir);
    if opts.write.is_some() {
        // The changelogs of the packages are not replaced. Find one that cannot be
        // read before the first one is written.
        for pkg in &packages {
            let path = std::path::Path::new(&pkg.path).join("CHANGELOG.md");
            let name = path.display().to_string();
            if existing_or_error(&workdir.join(&path), &name).is_none() {
                return 1;
            }
        }
    }

    // Root changelog (all commits).
    let code = run_full(dir, config, host, opts);
    if code != 0 {
        return code;
    }

    for pkg in &packages {
        let pkg_opts = ChangelogOptions {
            full: false,
            write: opts.write.as_ref().map(|_| None),
            range: None,
            package: Some(pkg.name.clone()),
            monorepo: true,
            tag_template: opts.tag_template.clone(),
            tag_prefix: opts.tag_prefix.clone(),
        };
        let code = run_package_changelog(dir, project_config, host, &pkg_opts, &pkg.name);
        if code != 0 {
            return code;
        }
    }

    0
}
