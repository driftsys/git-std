mod apply;
mod contract;
mod current_version;
pub(crate) mod detect;
mod error;
mod history;
mod lifecycle;
pub(crate) mod monorepo;
mod monorepo_options;
mod monorepo_root;
mod package_paths;
pub(crate) mod package_tags;
mod patch;
mod plan;
mod push;
mod release_section;
mod renamed_packages;
mod result;
mod shared_tags;
mod shared_version_file;
mod stable;
mod stable_config;
mod unreleased_changes;
mod version_facts;
mod version_files;

pub(in crate::cli) use current_version::{
    check_base_files, check_base_pattern_writes, check_readable, latest_release, project_version,
    root_version, written_packages,
};
pub(in crate::cli) use error::planned_tag_error;
pub(in crate::cli) use patch::next_patch;

use std::io::IsTerminal;
use std::path::Path;

use crate::app::OutputFormat;
use crate::config::{PackageConfig, ProjectConfig};
use crate::contract::{Diagnostic, print_json_error};
use crate::{git, ui};

/// Check the workspace list, package paths and tags before planning a bump.
pub(in crate::cli) fn check_workspace(root: &Path, config: &ProjectConfig) -> Result<(), String> {
    if let Some(manifest) = config.list_without_package(root) {
        return Err(format!(
            "monorepo = true but no packages found: \
             the workspace list in {manifest} gives no package"
        ));
    }
    package_paths::check_package_paths(root, config)?;
    shared_tags::check_shared_tags(root, config)
}

/// Resolve the packages required for a monorepo plan.
pub(in crate::cli) fn require_packages(
    root: &Path,
    config: &ProjectConfig,
) -> Result<Vec<PackageConfig>, &'static str> {
    let packages = config.resolved_packages(root);
    if packages.is_empty() {
        return Err(
            "monorepo = true but no packages found (configure [[packages]] or use a supported workspace layout)",
        );
    }
    Ok(packages)
}

/// Options for the bump subcommand.
pub struct BumpOptions {
    /// Print the plan without writing anything.
    pub dry_run: bool,
    /// Bump as pre-release (e.g. `2.0.0-rc.1`).
    pub prerelease: Option<String>,
    /// Force a specific version, or "patch"/"minor"/"major" to force that
    /// bump level even with no bump-worthy commits (e.g. a docs-only
    /// release).
    pub release_as: Option<String>,
    /// Use current version for initial changelog (no bump).
    pub first_release: bool,
    /// Confirm an intentional 0.x → 1.0 promotion (API-stability commitment).
    ///
    /// Required whenever a bump would cross from major `0` to major `1+`;
    /// without it, `git std bump` refuses with a non-zero exit. Has no
    /// effect on major bumps once already stable (e.g. `1.x` → `2.x`).
    pub first_major_release: bool,
    /// Skip tag creation.
    pub no_tag: bool,
    /// Skip commit and tag (update files only).
    pub no_commit: bool,
    /// Skip changelog generation.
    pub skip_changelog: bool,
    /// GPG-sign the commit and tag.
    pub sign: bool,
    /// Allow breaking changes in patch-only scheme.
    pub force: bool,
    /// Create a stable branch for patch-only releases.
    ///
    /// `None` = flag not used, `Some(None)` = `--stable` without value
    /// (auto-generate branch name), `Some(Some(name))` = custom branch name.
    pub stable: Option<Option<String>>,
    /// Use minor bump instead of major when advancing main after `--stable`.
    pub minor: bool,
    /// Output format (text or json).
    pub format: OutputFormat,
    /// Filter bump to specific package(s) (monorepo only).
    pub packages: Vec<String>,
    /// Push commit and tags to the given remote after tagging.
    ///
    /// `None` = flag not used, `Some(name)` = push to the named remote.
    pub push: Option<String>,
    /// Skip the branch confirmation prompt (`--yes` / `-y` / `GIT_STD_YES=1`).
    pub yes: bool,
    /// Expected dry-run identity required before any built-in mutation.
    pub expect_plan: Option<String>,
}

/// Context passed from the version-computation phase to the shared finalize logic.
pub(super) struct FinalizeContext<'a> {
    /// The new version string (semver or calver).
    pub(super) new_version: String,
    /// The previous version string, if any (used for changelog compare links).
    pub(super) prev_version: Option<&'a str>,
    /// Raw commits since the last tag, used for changelog generation.
    pub(super) raw_commits: &'a [(String, String)],
}

/// Whether bumping from `current` to `next` would promote the project from
/// pre-1.0 (major `0`) to a stable major version (`1+`).
///
/// This is a one-time API-stability commitment per [SemVer §4-5](https://semver.org/#spec-item-4),
/// distinct from later major bumps (e.g. `1.x` → `2.x`), which are routine
/// and never gated.
pub(super) fn crosses_first_major_boundary(
    current: &semver::Version,
    next: &semver::Version,
) -> bool {
    current.major == 0 && next.major >= 1
}

/// Run the bump subcommand. Returns the exit code.
pub fn run(config: &crate::config::ProjectConfig, opts: &BumpOptions) -> i32 {
    if opts.stable.is_some() && opts.format == OutputFormat::Json {
        return unsupported_contract(
            opts,
            "--stable does not expose the versioned JSON bump contract",
        );
    }
    if opts.stable.is_some() {
        if opts.release_as.is_some() {
            return unsupported_contract(opts, "--release-as cannot be used with --stable");
        }
        if opts.prerelease.is_some() {
            return unsupported_contract(opts, "--prerelease cannot be used with --stable");
        }
        if opts.first_release {
            return unsupported_contract(opts, "--first-release cannot be used with --stable");
        }
    } else if opts.minor {
        return unsupported_contract(opts, "--minor needs --stable");
    }
    if opts.expect_plan.is_some() && config.monorepo {
        return unsupported_contract(
            opts,
            "--expect-plan is supported only when monorepo = false",
        );
    }

    if config.monorepo
        && opts.stable.is_none()
        && let Some(message) = monorepo_options::unsupported_option(opts)
    {
        return unsupported_contract(opts, message);
    }

    if let Err(message) = crate::config::check_version_file_patterns(config) {
        return error::machine_or_human_error(opts, "GITSTD-IO-READ", message, 2);
    }

    if !opts.dry_run {
        match git::is_working_tree_dirty(std::path::Path::new(".")) {
            Ok(true) => {
                return error::machine_or_human_error(
                    opts,
                    "GITSTD-BUMP-DIRTY",
                    "bump requires a clean working tree and index; commit or remove pending changes first",
                    1,
                );
            }
            Err(error) => {
                return error::machine_or_human_error(
                    opts,
                    "GITSTD-GIT-OPERATION",
                    format!("cannot check working tree status: {error}"),
                    2,
                );
            }
            Ok(false) => {}
        }
    }

    // Branch guard: warn and prompt when bumping on a non-release branch.
    // Skipped for --dry-run (read-only), --yes, and GIT_STD_YES=1.
    if !opts.dry_run && !opts.yes {
        let env_yes = std::env::var("GIT_STD_YES")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);

        if !env_yes {
            let cwd = std::env::current_dir().unwrap_or_default();
            if let Ok(branch) = git::current_branch(&cwd) {
                // Detached HEAD → skip the check.
                if branch != "HEAD" {
                    let release = config.release_branch.as_deref().unwrap_or("main");
                    let on_release = branch == release
                        || (config.release_branch.is_none() && branch == "master");

                    if !on_release {
                        if opts.format == OutputFormat::Json {
                            return error::machine_or_human_error(
                                opts,
                                "GITSTD-BUMP-BRANCH",
                                format!(
                                    "current branch '{branch}' is not release branch '{release}'"
                                ),
                                1,
                            );
                        }
                        ui::warning(&format!("you are on branch '{branch}', not '{release}'"));
                        ui::warning(
                            "bumping here will create a version commit and tag on this branch",
                        );

                        if !std::io::stdin().is_terminal() {
                            ui::hint("use --yes / -y to bypass, or set GIT_STD_YES=1");
                            return 1;
                        }

                        match inquire::Confirm::new("Continue?")
                            .with_default(false)
                            .prompt()
                        {
                            Ok(true) => {}
                            _ => {
                                ui::error("bump cancelled");
                                return 1;
                            }
                        }
                    }
                }
            }
        }
    }

    // Before the plan of the bump, because the current version can come from these files.
    if let Ok(workdir) = git::workdir(std::path::Path::new(".")) {
        let is_stable = opts.stable.is_some();
        if let Err(failure) = current_version::check_readable(&workdir, config, is_stable) {
            return error::version_file_failure(opts, &workdir, &failure);
        }
        if let Err(message) = check_workspace(&workdir, config) {
            return error::machine_or_human_error(opts, "GITSTD-BUMP-PLAN", message, 2);
        }
    }

    if opts.stable.is_some() {
        return stable::run_stable(config, opts);
    }
    if config.monorepo {
        return monorepo::plan_monorepo_bump(config, opts, &opts.packages);
    }
    plan::dispatch(config, opts)
}

fn unsupported_contract(opts: &BumpOptions, message: &str) -> i32 {
    if opts.format == OutputFormat::Json {
        print_json_error(Diagnostic::operational("GITSTD-INVALID-ARGUMENT", message))
    } else {
        ui::error(message);
        2
    }
}

#[cfg(test)]
mod tests {
    use super::crosses_first_major_boundary;

    #[test]
    fn crosses_first_major_boundary_true_for_0_to_1() {
        let current = semver::Version::new(0, 10, 2);
        let next = semver::Version::new(1, 0, 0);
        assert!(crosses_first_major_boundary(&current, &next));
    }

    #[test]
    fn crosses_first_major_boundary_false_within_pre_1_0() {
        let current = semver::Version::new(0, 10, 2);
        let next = semver::Version::new(0, 11, 0);
        assert!(!crosses_first_major_boundary(&current, &next));
    }

    #[test]
    fn crosses_first_major_boundary_false_for_later_major_bumps() {
        let current = semver::Version::new(1, 4, 2);
        let next = semver::Version::new(2, 0, 0);
        assert!(!crosses_first_major_boundary(&current, &next));
    }

    #[test]
    fn crosses_first_major_boundary_false_for_same_major() {
        let current = semver::Version::new(1, 4, 2);
        let next = semver::Version::new(1, 5, 0);
        assert!(!crosses_first_major_boundary(&current, &next));
    }
}
