//! The release tags of the packages in a monorepo.

use std::collections::HashSet;
use std::path::Path;
use std::rc::Rc;

use standard_version::calver::parse::version_matches;

use crate::config::{PackageConfig, ProjectConfig, Scheme};
use crate::git::{self, GitError};

use super::current_version::package_version;

/// The tags of a repository, without those that do not count as a release of a package.
pub(crate) struct PackageTags {
    /// The commit and the name of each tag, newest first.
    tags: Vec<(String, String)>,
    /// The names of the tags in the history of the branch.
    history: Rc<HashSet<String>>,
    /// The text before the version in the tags of each package.
    prefixes: Vec<String>,
    calver_format: String,
}

impl PackageTags {
    /// Whether the tag `name` is on `commit` and counts as a release.
    pub(super) fn has(&self, commit: &str, name: &str) -> bool {
        self.tags.iter().any(|tag| tag.0 == commit && tag.1 == name)
    }

    /// These tags, without those with the name of `package` that are not its releases. This
    /// starts no Git process.
    pub(super) fn with_releases_of(
        &self,
        workdir: &Path,
        config: &ProjectConfig,
        package: &PackageConfig,
    ) -> Self {
        let mut tags = self.tags.clone();
        retain_releases(&mut tags, &self.history, workdir, config, package);
        Self {
            tags,
            history: Rc::clone(&self.history),
            prefixes: self.prefixes.clone(),
            calver_format: self.calver_format.clone(),
        }
    }

    /// Add the names of `packages`, whose tags can start with the name of another package.
    pub(super) fn add_names(&mut self, config: &ProjectConfig, packages: &[&PackageConfig]) {
        let prefix = |package: &&PackageConfig| {
            build_tag_name(&config.versioning.tag_template, &package.name, "")
        };
        self.prefixes.extend(packages.iter().map(prefix));
    }
}

/// The tags that can be releases of `packages`.
pub(crate) fn package_release_tags(
    workdir: &Path,
    config: &ProjectConfig,
    packages: &[PackageConfig],
) -> Result<PackageTags, GitError> {
    let mut tags = git::collect_tags(workdir)?;
    // The tag of a tree or a blob is not a release.
    let commits = git::collect_commit_tags(workdir)?;
    let commits: HashSet<&str> = commits.iter().map(|(_, name)| name.as_str()).collect();
    tags.retain(|(_, name)| commits.contains(name.as_str()));
    let history = git::tags_in_history(workdir)?;
    let mut prefixes = Vec::new();
    for package in packages {
        prefixes.push(retain_releases(
            &mut tags, &history, workdir, config, package,
        ));
    }
    let calver_format = config.versioning.calver_format.clone();
    Ok(PackageTags {
        tags,
        history: Rc::new(history),
        prefixes,
        calver_format,
    })
}

/// Remove the tags with the name of `package` that are not its releases. Return the text
/// before the version in its tags.
fn retain_releases(
    tags: &mut Vec<(String, String)>,
    history: &HashSet<String>,
    workdir: &Path,
    config: &ProjectConfig,
    package: &PackageConfig,
) -> String {
    let prefix = build_tag_name(&config.versioning.tag_template, &package.name, "");
    if resolve_scheme(package, &config.scheme) != Scheme::Calver {
        git::retain_releases(tags, history, &prefix, || {
            package_version(workdir, package, config)
        });
    }
    prefix
}

/// The commit and the name of the tag of the latest release of `package`, from which a
/// bump starts. `tags` are from [`package_release_tags`].
pub(crate) fn latest_package_release(
    tags: &PackageTags,
    config: &ProjectConfig,
    package: &PackageConfig,
) -> Option<(String, String)> {
    let template = &config.versioning.tag_template;
    let name = &package.name;
    let (id, version) = if resolve_scheme(package, &config.scheme) == Scheme::Calver {
        find_latest_calver_package_tag(tags, template, name)?
    } else {
        let (id, version) = find_latest_package_tag(tags, template, name)?;
        (id, version.to_string())
    };
    Some((id, build_tag_name(template, name, &version)))
}

/// Find the latest tag matching a per-package tag template.
///
/// Given a tag template like `{name}@{version}`, computes the prefix for
/// the package name (e.g. `core@`) and finds the best semver tag from the
/// pre-collected tag list.
pub(super) fn find_latest_package_tag(
    tags: &PackageTags,
    template: &str,
    pkg_name: &str,
) -> Option<(String, semver::Version)> {
    let prefix = template
        .replace("{name}", pkg_name)
        .replace("{version}", "");

    let mut best: Option<(String, semver::Version)> = None;
    for (oid, name) in &tags.tags {
        let ver_str = match name.strip_prefix(&prefix) {
            Some(s) => s,
            None => continue,
        };
        let ver = match semver::Version::parse(ver_str) {
            Ok(v) => v,
            Err(_) => continue,
        };
        match &best {
            Some((_, current_best)) if ver <= *current_best => {}
            _ => best = Some((oid.clone(), ver)),
        }
    }
    best
}

/// Find the latest calver tag matching a per-package tag template.
///
/// Calver tags are matched by date-sorted order (newest creator date first).
/// Returns `(commit_oid, version_string)`.
pub(super) fn find_latest_calver_package_tag(
    tags: &PackageTags,
    template: &str,
    pkg_name: &str,
) -> Option<(String, String)> {
    let prefix = template
        .replace("{name}", pkg_name)
        .replace("{version}", "");

    // With `{name}-{version}`, a tag of the package `core-2` starts with `core-` too.
    let longer: Vec<&String> = tags
        .prefixes
        .iter()
        .filter(|other| other.len() > prefix.len() && other.starts_with(&prefix))
        .collect();
    for (oid, name) in &tags.tags {
        let ver_str = match name.strip_prefix(&prefix) {
            Some(s) => s,
            None => continue,
        };
        // Without a separator, the prefix of `core2` is also the start of `core2026.1.0`.
        if longer.iter().any(|other| name.starts_with(other.as_str()))
            && !matches!(version_matches(&tags.calver_format, ver_str), Ok(true))
        {
            continue;
        }
        if ver_str.starts_with(|c: char| c.is_ascii_digit()) {
            return Some((oid.clone(), ver_str.to_string()));
        }
    }
    None
}

/// Resolve the effective versioning scheme for a package.
pub(super) fn resolve_scheme(pkg: &PackageConfig, global: &Scheme) -> Scheme {
    pkg.scheme.clone().unwrap_or_else(|| global.clone())
}

/// Build a tag name from the template, package name, and version string.
pub(super) fn build_tag_name(template: &str, pkg_name: &str, version: &str) -> String {
    template
        .replace("{name}", pkg_name)
        .replace("{version}", version)
}
