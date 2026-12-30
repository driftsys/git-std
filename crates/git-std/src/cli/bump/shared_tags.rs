//! Stops a bump when release tags cannot be told apart, or planned tags
//! collide.

use std::collections::HashMap;
use std::path::Path;

use standard_version::calver::{CalverDate, next_version};

use crate::config::{ProjectConfig, Scheme};
use crate::git::{self, CaseCollision};

use super::BumpOptions;
use super::error::machine_or_human_error;
use super::monorepo::PackageBumpPlan;
use super::monorepo_root::RootPlan;
use super::package_tags::{build_tag_name, resolve_scheme};

/// Report ambiguous names or release tag prefixes and return the exit code.
/// The tags of one release would also count as releases of the other one.
pub(super) fn refuse_shared_tags(
    opts: &BumpOptions,
    workdir: &Path,
    config: &ProjectConfig,
) -> Result<(), i32> {
    check_shared_tags(workdir, config)
        .map_err(|message| machine_or_human_error(opts, "GITSTD-BUMP-PLAN", message, 2))
}

/// Check package names and tag templates before planning releases.
pub(super) fn check_shared_tags(workdir: &Path, config: &ProjectConfig) -> Result<(), String> {
    if !config.monorepo {
        return Ok(());
    }
    let template = &config.versioning.tag_template;
    let packages = config.resolved_packages(workdir);
    for (index, second) in packages.iter().enumerate() {
        let tag = build_tag_name(template, &second.name, "");
        let mut earlier = packages[..index].iter();
        let Some(first) = earlier.find(|first| build_tag_name(template, &first.name, "") == tag)
        else {
            continue;
        };
        let message = if first.name == second.name {
            format!(
                "two packages have the name '{}': {} and {} (give each package its own name)",
                first.name, first.path, second.path
            )
        } else {
            format!(
                "the packages '{}' ({}) and '{}' ({}) would have the same tags: \
                 tag_template \"{template}\" needs {{name}}",
                first.name, first.path, second.name, second.path
            )
        };
        return Err(message);
    }
    let root = (
        "the root".to_string(),
        config.versioning.tag_prefix.clone(),
        config.scheme.clone(),
    );
    let packages: Vec<_> = packages
        .iter()
        .map(|package| {
            (
                format!("the package '{}' ({})", package.name, package.path),
                build_tag_name(template, &package.name, ""),
                resolve_scheme(package, &config.scheme),
            )
        })
        .collect();
    for (name, prefix, _) in &packages {
        if *prefix == root.1 {
            return Err(format!(
                "{name} and the root would have the same tags: both tag prefixes are '{prefix}' \
                 (change versioning.tag_template or versioning.tag_prefix)"
            ));
        }
    }

    let releases: Vec<_> = std::iter::once(&root).chain(packages.iter()).collect();
    for (index, first) in releases.iter().enumerate() {
        for second in &releases[index + 1..] {
            for (reader, other) in [(first, second), (second, first)] {
                let versions = example_versions(&other.2, &config.versioning.calver_format);
                if versions
                    .iter()
                    .any(|version| reads_tags_of(&reader.1, &other.1, &reader.2, template, version))
                {
                    return Err(format!(
                        "the tags of {} would also count as releases of {}: the tag prefix '{}' \
                         is the tag prefix '{}' followed by the start of a version \
                         (change versioning.tag_template or versioning.tag_prefix)",
                        other.0, reader.0, other.1, reader.1
                    ));
                }
            }
        }
    }
    Ok(())
}

/// Versions that a release with `scheme` can get. The month and the day have two
/// digits without a leading zero, so that the text is valid semver if the format allows
/// it. A format such as `YYYY.PATCHMM.DD` allows it only from the second version on.
fn example_versions(scheme: &Scheme, calver_format: &str) -> Vec<String> {
    let date = CalverDate {
        year: 2026,
        month: 12,
        day: 28,
        iso_week: 53,
        day_of_week: 1,
    };
    let first = match scheme {
        Scheme::Calver => next_version(calver_format, date, None).ok(),
        _ => None,
    };
    let Some(first) = first else {
        return vec!["1.0.0".to_string()];
    };
    let second = next_version(calver_format, date, Some(&first)).ok();
    std::iter::once(first).chain(second).collect()
}

/// Whether a release with the tag prefix `reader` takes the tag of `version` with the
/// longer tag prefix `other` as its own.
fn reads_tags_of(
    reader: &str,
    other: &str,
    scheme: &Scheme,
    template: &str,
    version: &str,
) -> bool {
    *scheme != Scheme::Calver
        && template.ends_with("{version}")
        && other != reader
        && other
            .strip_prefix(reader)
            .is_some_and(|rest| semver::Version::parse(&format!("{rest}{version}")).is_ok())
}

/// Report two planned releases with the same tag, or with tags or tag directories
/// that differ only in letter case, and return the exit code. A bump that creates no tag can go on.
pub(super) fn refuse_equal_tags(
    dir: &Path,
    opts: &BumpOptions,
    root: Option<&RootPlan>,
    packages: &[PackageBumpPlan],
) -> Result<(), i32> {
    if opts.no_tag || opts.no_commit {
        return Ok(());
    }
    let root = root.map(|plan| ("the root".to_string(), &plan.tag));
    let packages = packages
        .iter()
        .map(|plan| (format!("the package '{}'", plan.name), &plan.tag_name));
    let planned: Vec<_> = root.into_iter().chain(packages).collect();
    if let Some(message) = equal_tag_error(&planned) {
        return Err(machine_or_human_error(opts, "GITSTD-BUMP-PLAN", message, 2));
    }
    if git::ignores_letter_case(dir) {
        for (index, (second, tag)) in planned.iter().enumerate() {
            for (first, first_tag) in &planned[..index] {
                let reason = match git::case_collision(first_tag, tag) {
                    Some(CaseCollision::Name) => "which are one tag".into(),
                    Some(CaseCollision::Directory) => {
                        let (first, second) = git::collision_directories(first_tag, tag).unwrap();
                        format!("whose directories '{first}' and '{second}' are one directory")
                    }
                    None => continue,
                };
                let message = format!(
                    "{first} and {second} would get the tags '{first_tag}' and '{tag}', \
                     {reason} on a file system that ignores letter case \
                     (change the name of a package, versioning.tag_template or versioning.tag_prefix)"
                );
                return Err(machine_or_human_error(opts, "GITSTD-BUMP-PLAN", message, 2));
            }
        }
    }
    Ok(())
}

fn equal_tag_error(planned: &[(String, &String)]) -> Option<String> {
    let mut releases = HashMap::new();
    for (second, tag) in planned {
        if let Some(first) = releases.insert(tag, second) {
            return Some(format!(
                "{first} and {second} would both get the tag '{tag}' \
                 (change versioning.tag_template or versioning.tag_prefix)"
            ));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefix_rules() {
        let joined = "{name}{version}";
        for (reader, other, scheme, template, expected) in [
            ("core", "core", Scheme::Semver, joined, false),
            ("core", "core2", Scheme::Semver, joined, true),
            ("core2", "core", Scheme::Semver, joined, false),
            (
                "core-",
                "core-2-",
                Scheme::Semver,
                "{name}-{version}",
                false,
            ),
            (
                "core@",
                "core@2@",
                Scheme::Semver,
                "{name}@{version}",
                false,
            ),
            ("core", "core0", Scheme::Semver, joined, false),
            ("core", "core1.2.3-", Scheme::Patch, joined, true),
            ("core", "core2", Scheme::Calver, joined, false),
            ("core", "core2", Scheme::Semver, "{version}{name}", false),
        ] {
            assert_eq!(
                reads_tags_of(reader, other, &scheme, template, "1.0.0"),
                expected,
                "{reader} {other} {scheme:?} {template}"
            );
        }
    }

    #[test]
    fn calver_tags_that_are_no_semver_version_do_not_count() {
        for (format, expected) in [
            ("YYYY.MM.PATCH", true),
            ("YYYY.0M.PATCH", true),
            ("YYYY.PATCHMM.DD", true),
            ("YYYY.PATCH", false),
            ("YYYY.MM.DD.PATCH", false),
        ] {
            let versions = example_versions(&Scheme::Calver, format);
            let template = "{name}{version}";
            let is_read = versions
                .iter()
                .any(|version| reads_tags_of("core", "core2", &Scheme::Semver, template, version));
            assert_eq!(is_read, expected, "{format}: {versions:?}");
        }
    }

    #[test]
    fn equal_planned_tags_message() {
        let planned = [
            ("the root".to_string(), &"v1.1.0".to_string()),
            ("the package 'one'".to_string(), &"v1.1.0".to_string()),
        ];
        assert_eq!(
            equal_tag_error(&planned).unwrap(),
            "the root and the package 'one' would both get the tag 'v1.1.0' (change versioning.tag_template or versioning.tag_prefix)"
        );
    }
}
