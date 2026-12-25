use std::path::{Path, PathBuf};

use anyhow::Result;
use standard_changelog::{ChangelogConfig, RepoHost, VersionRelease};

use crate::config::ProjectConfig;
use crate::git;
use crate::ui;

/// Options for the changelog subcommand.
pub struct ChangelogOptions {
    /// Regenerate the entire changelog from the first commit.
    pub full: bool,
    /// Write to file. `None` = stdout, `Some(None)` = `CHANGELOG.md` in the root
    /// of the work tree or of the package, `Some(Some(path))` = `path`.
    pub write: Option<Option<String>>,
    /// Optional git revision range (e.g. `v1.0.0..v2.0.0`).
    pub range: Option<String>,
    /// Generate changelog for a specific package (monorepo only).
    pub package: Option<String>,
    /// Whether monorepo mode is enabled.
    pub monorepo: bool,
    /// Tag template for per-package tags.
    pub tag_template: String,
    /// Tag prefix for root tags.
    pub tag_prefix: String,
}

const DEFAULT_FILE: &str = "CHANGELOG.md";

impl ChangelogOptions {
    /// The file to write and its name in messages. `None` = stdout.
    ///
    /// Not for the changelog of a package, whose path is relative to the package.
    fn output_file(&self) -> Option<(PathBuf, &str)> {
        Some(match self.write.as_ref()? {
            Some(path) => (PathBuf::from(path), path),
            None => {
                let root = git::workdir(Path::new(".")).unwrap_or_default();
                (root.join(DEFAULT_FILE), DEFAULT_FILE)
            }
        })
    }
}

/// Run the changelog subcommand. Returns the exit code.
pub fn run(
    project_config: &ProjectConfig,
    config: &ChangelogConfig,
    opts: &ChangelogOptions,
) -> i32 {
    let dir = std::path::Path::new(".");
    let host = git::detect_host(dir);

    // Per-package changelog mode.
    if let Some(ref pkg_name) = opts.package {
        if !opts.monorepo {
            ui::error("--package requires monorepo = true");
            return 1;
        }
        return run_package_changelog(dir, project_config, &host, opts, pkg_name);
    }

    // Full mode in monorepo also updates the changelogs of the packages.
    if opts.full && opts.monorepo {
        return run_full_monorepo(dir, project_config, config, &host, opts);
    }

    if let Some(ref range) = opts.range {
        run_range(dir, config, &host, opts, range)
    } else if opts.full {
        run_full(dir, config, &host, opts)
    } else {
        run_incremental(dir, config, &host, opts)
    }
}

/// Full regeneration: render all releases from git history.
fn run_full(
    dir: &std::path::Path,
    config: &ChangelogConfig,
    host: &RepoHost,
    opts: &ChangelogOptions,
) -> i32 {
    let releases = match build_releases(dir, config, &opts.tag_prefix) {
        Ok(r) => r,
        Err(e) => {
            ui::error(&e.to_string());
            return 1;
        }
    };

    if releases.is_empty() {
        ui::error("no releases found");
        return 1;
    }

    let output = standard_changelog::render(&releases, config, host);
    write_output(&output, opts)
}

/// Incremental: render only unreleased commits and prepend to existing file.
fn run_incremental(
    dir: &std::path::Path,
    config: &ChangelogConfig,
    host: &RepoHost,
    opts: &ChangelogOptions,
) -> i32 {
    let release = match build_unreleased(dir, config) {
        Ok(Some(r)) => r,
        Ok(None) => {
            ui::print("no unreleased changes found");
            return 0;
        }
        Err(e) => {
            ui::error(&e.to_string());
            return 1;
        }
    };

    let Some((path, name)) = opts.output_file() else {
        let section = standard_changelog::render_version(&release, config, host);
        println!("# {}\n", config.title);
        print!("{section}");
        return 0;
    };

    let Some(existing) = existing_or_error(&path, name) else {
        return 1;
    };
    let output = standard_changelog::prepend_release(&existing, &release, config, host);
    write_output(&output, opts)
}

/// The content of the changelog in `path`, which is empty if the file does not
/// exist. Any other failure is an error, because the caller would replace a file
/// that it has not read.
pub(crate) fn existing_changelog(path: &std::path::Path) -> std::io::Result<String> {
    match std::fs::read_to_string(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        content => content,
    }
}

/// Like [`existing_changelog`], but reports an error with the `name` of the file.
fn existing_or_error(path: &std::path::Path, name: &str) -> Option<String> {
    existing_changelog(path)
        .map_err(|e| ui::error(&format!("cannot read {name}: {e}")))
        .ok()
}

/// Write output to stdout or file.
fn write_output(content: &str, opts: &ChangelogOptions) -> i32 {
    match opts.output_file() {
        None => {
            print!("{content}");
        }
        Some((path, name)) => {
            if let Err(e) = std::fs::write(path, content) {
                ui::error(&format!("cannot write {name}: {e}"));
                return 1;
            }
            ui::info(&format!("wrote {name}"));
        }
    }
    0
}

/// Shorten each commit id to 7 characters and call `f` with `(&str, &str)` pairs.
fn with_commit_pairs<T>(commits: &[(String, String)], f: impl FnOnce(&[(&str, &str)]) -> T) -> T {
    let pairs: Vec<(String, &str)> = commits
        .iter()
        .map(|(oid, msg)| (oid[..7].to_string(), msg.as_str()))
        .collect();
    let refs: Vec<(&str, &str)> = pairs.iter().map(|(h, m)| (h.as_str(), *m)).collect();
    f(&refs)
}

/// Convert raw `(String, String)` commits to `(&str, &str)` pairs and call
/// `standard_changelog::build_release`.
pub(crate) fn build_release_from_commits(
    commits: &[(String, String)],
    version: &str,
    prev_tag: Option<&str>,
    config: &ChangelogConfig,
) -> Option<VersionRelease> {
    with_commit_pairs(commits, |refs| {
        standard_changelog::build_release(refs, version, prev_tag, config)
    })
}

/// Convert raw `(String, String)` commits to `(&str, &str)` pairs and call
/// `standard_changelog::build_tagged_release`.
///
/// Always returns a release, even when no commit is visible. Use this for
/// tagged versions; use [`build_release_from_commits`] for "Unreleased".
pub(crate) fn build_tagged_release_from_commits(
    commits: &[(String, String)],
    version: &str,
    prev_tag: Option<&str>,
    config: &ChangelogConfig,
) -> VersionRelease {
    with_commit_pairs(commits, |refs| {
        standard_changelog::build_tagged_release(refs, version, prev_tag, config)
    })
}

/// Build only the unreleased version (commits since the last tag).
fn build_unreleased(
    dir: &std::path::Path,
    config: &ChangelogConfig,
) -> Result<Option<VersionRelease>> {
    let tags = git::collect_tags(dir)?;

    let head_oid = git::head_oid(dir)?;
    let newest_tag_oid = tags.first().map(|(oid, _)| oid.as_str());

    if newest_tag_oid == Some(head_oid.as_str()) {
        return Ok(None);
    }

    let commits = git::walk_commits(dir, &head_oid, newest_tag_oid)?;
    let newest_tag_name = tags.first().map(|(_, name)| name.as_str());

    let mut release =
        match build_release_from_commits(&commits, "Unreleased", newest_tag_name, config) {
            Some(r) => r,
            None => return Ok(None),
        };

    release.date = git::commit_date(dir, &head_oid)?;
    Ok(Some(release))
}

/// Render a changelog for a specific git revision range (e.g. `v1.0.0..v2.0.0`).
fn run_range(
    dir: &std::path::Path,
    config: &ChangelogConfig,
    host: &RepoHost,
    opts: &ChangelogOptions,
    range: &str,
) -> i32 {
    let (from_spec, to_spec) = match range.split_once("..") {
        Some(pair) => pair,
        None => {
            ui::error("range must contain '..' (e.g. v1.0.0..v2.0.0)");
            return 1;
        }
    };

    let from_oid = match git::resolve_rev(dir, from_spec) {
        Ok(oid) => oid,
        Err(e) => {
            ui::error(&format!("cannot resolve '{from_spec}': {e}"));
            return 1;
        }
    };

    let to_oid = match git::resolve_rev(dir, to_spec) {
        Ok(oid) => oid,
        Err(e) => {
            ui::error(&format!("cannot resolve '{to_spec}': {e}"));
            return 1;
        }
    };

    let commits = match git::walk_commits(dir, &to_oid, Some(&from_oid)) {
        Ok(c) => c,
        Err(e) => {
            ui::error(&e.to_string());
            return 1;
        }
    };

    // If the range produced no commits, check if the user reversed the arguments.
    // Probe the inverse direction — if that yields commits, the range is backwards.
    if commits.is_empty() {
        let inverse_has_commits = git::walk_commits(dir, &from_oid, Some(&to_oid))
            .map(|c| !c.is_empty())
            .unwrap_or(false);
        if inverse_has_commits {
            ui::warning(&format!("range '{range}' is empty"));
            ui::hint(&format!("did you mean '{to_spec}..{from_spec}'?"));
            return 1;
        }
    }

    // Use the "to" ref as the version label, stripping a leading 'v' if present.
    // A full tag ref (`refs/tags/X`) is the same end as the tag name `X`.
    let to_name = to_spec.strip_prefix("refs/tags/").unwrap_or(to_spec);
    let version = to_name.strip_prefix('v').unwrap_or(to_name);
    let from_name = from_spec.strip_prefix("refs/tags/").unwrap_or(from_spec);

    // A range that ends at a tag and contains at least one commit describes a
    // release, with the maintenance line when no commit is visible. An empty
    // range, or any other end ref with nothing visible, has nothing to report.
    let ends_at_release =
        !commits.is_empty() && git::resolve_rev(dir, &format!("refs/tags/{to_name}")).is_ok();
    let release = if ends_at_release {
        Some(build_tagged_release_from_commits(
            &commits,
            version,
            Some(from_name),
            config,
        ))
    } else {
        build_release_from_commits(&commits, version, Some(from_name), config)
    };
    let release = match release {
        Some(mut r) => {
            // Use the commit date of the "to" ref.
            if let Ok(date) = git::commit_date(dir, &to_oid) {
                r.date = date;
            }
            r
        }
        None => {
            ui::info(&format!("no conventional commits found in range {range}"));
            return 0;
        }
    };

    let Some((path, name)) = opts.output_file() else {
        let section = standard_changelog::render_version(&release, config, host);
        print!("{section}");
        return 0;
    };

    let Some(existing) = existing_or_error(&path, name) else {
        return 1;
    };
    let output = standard_changelog::prepend_release(&existing, &release, config, host);
    write_output(&output, opts)
}

/// Build version releases from git history.
fn build_releases(
    dir: &std::path::Path,
    config: &ChangelogConfig,
    tag_prefix: &str,
) -> Result<Vec<VersionRelease>> {
    let tags = git::collect_tags(dir)?;

    let mut releases = Vec::new();

    // Collect commits between HEAD and the newest tag as "Unreleased".
    let head_oid = git::head_oid(dir)?;
    let newest_tag_oid = tags.first().map(|(oid, _)| oid.as_str());
    if newest_tag_oid != Some(head_oid.as_str()) {
        let unreleased_commits = git::walk_commits(dir, &head_oid, newest_tag_oid)?;
        if let Some(release) =
            build_release_from_commits(&unreleased_commits, "Unreleased", None, config)
        {
            let mut release = release;
            release.date = git::commit_date(dir, &head_oid)?;
            releases.push(release);
        }
    }

    let tags = one_tag_per_commit(tags, tag_prefix);

    for (i, (tag_oid, tag_name)) in tags.iter().enumerate() {
        let prev_tag = tags.get(i + 1).map(|(_, name)| name.clone());
        let prev_oid = tags.get(i + 1).map(|(oid, _)| oid.as_str());

        let version = tag_name.strip_prefix('v').unwrap_or(tag_name);

        let date = git::commit_date(dir, tag_oid)?;

        let commits = git::walk_commits(dir, tag_oid, prev_oid)?;

        // A release always contains its own commits. An empty range is an
        // extra tag (for example `latest`) and is not a release.
        if commits.is_empty() {
            continue;
        }

        let mut release =
            build_tagged_release_from_commits(&commits, version, prev_tag.as_deref(), config);
        release.date = date;
        releases.push(release);
    }

    Ok(releases)
}

/// Whether a tag name looks like a version: a digit follows `tag_prefix`, or,
/// for a name that does not start with a non-empty `tag_prefix`, a digit
/// follows an optional `v`.
fn is_version_like(name: &str, tag_prefix: &str) -> bool {
    let rest = match name.strip_prefix(tag_prefix) {
        Some(rest) if !tag_prefix.is_empty() => rest,
        _ => name.strip_prefix('v').unwrap_or(name),
    };
    rest.starts_with(|c: char| c.is_ascii_digit())
}

/// Keep one tag per commit, preferring a version-like name over other names
/// such as `latest` or `core@1.2.3`.
///
/// A name is version-like when it starts with a digit after `tag_prefix` is
/// removed, or, when it does not start with `tag_prefix`, after an optional
/// `v` is removed.
///
/// The input is ordered newest first; the kept tag takes the position of the
/// first tag seen for its commit.
fn one_tag_per_commit(tags: Vec<(String, String)>, tag_prefix: &str) -> Vec<(String, String)> {
    let mut kept: Vec<(String, String)> = Vec::new();
    for (oid, name) in tags {
        match kept.iter_mut().find(|(kept_oid, _)| *kept_oid == oid) {
            Some((_, kept_name)) => {
                if !is_version_like(kept_name, tag_prefix) && is_version_like(&name, tag_prefix) {
                    *kept_name = name;
                }
            }
            None => kept.push((oid, name)),
        }
    }
    kept
}

// ── Per-package changelog ──────────────────────────────────────────

/// Generate changelog for a single package using path-filtered commits and the
/// changelog settings of the package.
fn run_package_changelog(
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

    let tags = match git::collect_tags(dir) {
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
fn run_full_monorepo(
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

#[cfg(test)]
mod tests {
    use super::is_version_like;

    #[test]
    fn empty_prefix_falls_back_to_optional_v() {
        assert!(is_version_like("v1.0.0", ""));
        assert!(is_version_like("1.0.0", ""));
        assert!(!is_version_like("latest", ""));
    }

    #[test]
    fn name_with_prefix_needs_a_digit_after_the_prefix() {
        assert!(is_version_like("app-1.0.1", "app-"));
        assert!(!is_version_like("app-latest", "app-"));
    }

    #[test]
    fn name_without_prefix_falls_back_to_optional_v() {
        assert!(is_version_like("v1.0.1", "app-"));
        assert!(is_version_like("1.0.1", "app-"));
        assert!(!is_version_like("core@1.0.1", "app-"));
        assert!(!is_version_like("app-v1.0.1", "app-"));
    }
}
