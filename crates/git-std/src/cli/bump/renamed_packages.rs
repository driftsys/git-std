//! Stops a bump for a package whose last release has a tag with the name of its directory.
//!
//! The bump looks for the tags with the name of the package. Without one, it would release
//! all commits of the package again.

use std::path::Path;

use semver::Version;

use crate::config::{PackageConfig, ProjectConfig, Scheme};
use crate::git::GitError;
use crate::git::cmd::{git, git_success};

use super::BumpOptions;
use super::current_version::package_version;
use super::error::{git_failure, machine_or_human_error};
use super::package_tags::{
    PackageTags, build_tag_name, find_latest_package_tag, latest_package_release,
    package_release_tags, resolve_scheme,
};

/// Report the discovered packages that can have their last release under the name of their
/// directory, and return the exit code.
pub(super) fn refuse_renamed_packages(
    opts: &BumpOptions,
    workdir: &Path,
    config: &ProjectConfig,
    packages: &[PackageConfig],
) -> Result<(), i32> {
    if !config.packages.is_empty() {
        return Ok(());
    }
    let ignores_case = crate::git::ignores_letter_case(workdir);
    let result = find_renamed(workdir, config, packages)
        .and_then(|renamed| Ok((tag_commands(workdir, &renamed, ignores_case)?, renamed)));
    let (commands, renamed) =
        result.map_err(|error| git_failure(opts, format!("cannot read tags: {error}")))?;
    if renamed.is_empty() {
        return Ok(());
    }
    let names: Vec<_> = renamed
        .iter()
        .map(|package| format!("'{}' (tag '{}')", package.name, package.tag))
        .collect();
    let commands = match commands.is_empty() {
        true => ". ".to_string(),
        false => format!(":\n  {}\n", commands.join("\n  ")),
    };
    let mut message = format!(
        "a release tag has the name of a directory and not the name of the package in it: {}. \
         If it is the last release of the package, add a tag with the name of the package to \
         the same commit and push this tag by its name{commands}Otherwise, list all packages \
         in [[packages]]",
        names.join(", ")
    );
    if ignores_case {
        for package in renamed
            .iter()
            .filter(|package| package.has_case_collision())
        {
            message.push_str(&format!(
                ". On this file system, the tag '{}' cannot be added beside '{}', because \
                 they differ only in letter case: give the package '{}' the name '{}', \
                 in its manifest or in [[packages]]",
                package.own_tag, package.tag, package.name, package.directory_name
            ));
        }
    }
    Err(machine_or_human_error(opts, "GITSTD-BUMP-PLAN", message, 2))
}

struct Renamed {
    name: String,
    directory_name: String,
    /// The tag with the name of the directory.
    tag: String,
    commit: String,
    /// The same tag with the name of the package.
    own_tag: String,
    /// Whether the version files of the package have the version of the tag.
    is_in_files: bool,
}

impl Renamed {
    fn has_case_collision(&self) -> bool {
        self.own_tag != self.tag && self.own_tag.to_lowercase() == self.tag.to_lowercase()
    }
}

/// Packages with a release tag named after their directory on a commit with
/// that directory, if no package has this name. A package with its own release tag counts only if its
/// version files confirm the higher version of the directory tag.
fn find_renamed(
    workdir: &Path,
    config: &ProjectConfig,
    packages: &[PackageConfig],
) -> Result<Vec<Renamed>, GitError> {
    let versioning = &config.versioning;
    let mut pairs = Vec::new();
    for package in packages {
        let name = Path::new(&package.path).file_name();
        let name = name.and_then(|name| name.to_str()).unwrap_or_default();
        // Tags with the prefix of the root are releases of the root.
        let is_root = build_tag_name(&versioning.tag_template, name, "") == versioning.tag_prefix;
        if !name.is_empty() && !is_root && packages.iter().all(|other| other.name != name) {
            let mut directory = package.clone();
            directory.name = name.to_string();
            pairs.push((package, directory));
        }
    }
    let directories: Vec<_> = pairs.iter().map(|(_, directory)| directory).collect();
    let mut all_tags = package_release_tags(workdir, config, packages)?;
    all_tags.add_names(config, &directories);

    let mut renamed = Vec::new();
    for (package, directory) in &pairs {
        // Two directories can have the same name. For each package, only its own version files
        // decide which tags outside the history count.
        let tags = all_tags.with_releases_of(workdir, config, directory);
        let Some((commit, tag)) = latest_package_release(&tags, config, directory) else {
            continue;
        };
        let prefix = |name: &str| build_tag_name(&config.versioning.tag_template, name, "");
        let version = tag.strip_prefix(&prefix(&directory.name));
        let version = version.unwrap_or_default();
        let has_release = latest_package_release(&tags, config, package).is_some();
        if has_release && !is_higher(version, &tags, config, package) {
            continue;
        }
        // Another package with this directory name has the same release under its own name.
        let is_taken = pairs.iter().any(|(other, d)| {
            d.name == directory.name && tags.has(&commit, &(prefix(&other.name) + version))
        });
        let mut is_in_files = has_version(workdir, config, package, version) && !is_taken;
        if has_release && !is_in_files || !has_directory(workdir, &commit, package)? {
            continue;
        }
        // A moved package may also have had this directory name.
        if is_in_files {
            for other in packages {
                if other.name != package.name
                    && tags.has(&commit, &(prefix(&other.name) + version))
                    && !has_directory(workdir, &commit, other)?
                    && had_directory_named(workdir, &commit, &directory.name, other, package)?
                {
                    is_in_files = false;
                    break;
                }
            }
        }
        if has_release && !is_in_files {
            continue;
        }
        renamed.push(Renamed {
            name: package.name.clone(),
            directory_name: directory.name.clone(),
            own_tag: prefix(&package.name) + version,
            tag,
            commit,
            is_in_files,
        });
    }
    renamed.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(renamed)
}

/// Whether `version` is higher than the one of each release that `package` has under its own
/// name. This has no meaning for calver.
fn is_higher(
    version: &str,
    tags: &PackageTags,
    config: &ProjectConfig,
    package: &PackageConfig,
) -> bool {
    let own = find_latest_package_tag(tags, &config.versioning.tag_template, &package.name);
    resolve_scheme(package, &config.scheme) != Scheme::Calver
        && own
            .zip(Version::parse(version).ok())
            .is_some_and(|((_, own), version)| own.cmp_precedence(&version).is_lt())
}

/// Whether the version files of `package` have `version`.
fn has_version(
    workdir: &Path,
    config: &ProjectConfig,
    package: &PackageConfig,
    version: &str,
) -> bool {
    let in_files = package_version(workdir, package, config);
    let version = Version::parse(version).ok();
    in_files
        .zip(version)
        .is_some_and(|(in_files, version)| in_files.cmp_precedence(&version).is_eq())
}

/// The path of the directory of `package` as Git lists it.
fn directory_path(package: &PackageConfig) -> String {
    let path = crate::config::without_dots(Path::new(&package.path));
    let names = path.iter().filter_map(|name| name.to_str());
    names.collect::<Vec<_>>().join("/")
}

/// Whether `commit` has the directory of `package`.
fn has_directory(workdir: &Path, commit: &str, package: &PackageConfig) -> Result<bool, GitError> {
    let path = directory_path(package);
    let args = [
        "ls-tree",
        "-d",
        "--name-only",
        "--full-tree",
        commit,
        "--",
        &path,
    ];
    Ok(!git(workdir, &args)?.is_empty())
}

/// Whether `owner` had a directory with the last name `name` in `commit`, other than the one
/// of `package`: a version file there contains its name.
fn had_directory_named(
    workdir: &Path,
    commit: &str,
    name: &str,
    owner: &PackageConfig,
    package: &PackageConfig,
) -> Result<bool, GitError> {
    let path = directory_path(package);
    let args = ["ls-tree", "-r", "--name-only", "--full-tree", "-z", commit];
    let files = git(workdir, &args)?;
    let mut manifests = files.split_terminator('\0').filter(|file| {
        file.rsplit_once('/').is_some_and(|(directory, file)| {
            directory != path
                && directory.rsplit('/').next() == Some(name)
                && crate::ecosystem::is_version_file(file)
        })
    });
    Ok(manifests.any(|file| {
        let content = git(workdir, &["show", &format!("{commit}:{file}")]);
        content.is_ok_and(|content| content.contains(&owner.name))
    }))
}

/// The commands that add the missing tags. There is none for a package whose release is not
/// sure, if a shell would read a character of the tag, or if the two names
/// differ only in letter case on a file system that ignores letter case.
fn tag_commands(
    workdir: &Path,
    renamed: &[Renamed],
    ignores_case: bool,
) -> Result<Vec<String>, GitError> {
    let mut commands = Vec::new();
    let sure: Vec<_> = renamed.iter().filter(|r| r.is_in_files).collect();
    for package in &sure {
        let Renamed {
            own_tag, commit, ..
        } = package;
        let is_plain = |c: char| c.is_ascii_alphanumeric() || "@/._+-".contains(c);
        let is_shared = sure.iter().filter(|r| r.tag == package.tag).count() > 1;
        let reference = format!("refs/tags/{own_tag}");
        if !is_shared
            && !(ignores_case && package.has_case_collision())
            && own_tag.chars().all(is_plain)
            && !git_success(workdir, &["show-ref", "--verify", "--quiet", &reference])?
        {
            commands.push(format!("git tag {own_tag} {commit}"));
        }
    }
    Ok(commands)
}
