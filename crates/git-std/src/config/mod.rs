use std::path::Path;

use serde::Serialize;

mod cargo_workspace;
mod check;
#[cfg(test)]
mod check_tests;
#[cfg(test)]
mod deno_pattern_tests;
mod deno_workspace;
pub(crate) mod deps;
#[cfg(test)]
mod glob_root_tests;
mod letter_case;
mod load;
mod manifest;
mod npm_search;
mod npm_workspace;
mod path_search;
#[cfg(test)]
mod path_search_tests;
mod scope_hint;
mod version_files;
mod workspace;
pub(crate) use letter_case::is_same_file;

pub(crate) use cargo_workspace::{is_excluded, without_dots};
pub(crate) use load::read;
pub use load::{UnknownKeys, load};
pub(crate) use load::{default_config, parse};
pub(crate) use manifest::{InvalidManifest, parse_json, syntax_cause};
pub(crate) use npm_workspace::split_entry;
pub use scope_hint::{meta_scope_suggested, unmatched_scope_dir};
pub(crate) use version_files::{
    check_version_file_patterns, expand_braces, find_custom_version_files, is_glob,
    resolve_custom_version_files,
};
pub(crate) use workspace::discover_packages;

#[cfg(test)]
mod tests;

/// Directory patterns scanned for auto-discovered scopes.
pub(crate) const SCOPE_DIRS: &[&str] = &["crates", "packages", "modules"];

/// Discover scope names from workspace directory layout.
///
/// Scans `crates/*/`, `packages/*/`, `modules/*/` under `repo_root` and
/// returns the sorted, deduplicated directory names.
pub fn discover_scopes(repo_root: &Path) -> Vec<String> {
    let mut scopes = Vec::new();
    for dir in SCOPE_DIRS {
        let parent = repo_root.join(dir);
        if let Ok(entries) = std::fs::read_dir(&parent) {
            for entry in entries.flatten() {
                if entry.path().is_dir()
                    && let Some(name) = entry.file_name().to_str()
                {
                    scopes.push(name.to_string());
                }
            }
        }
    }
    scopes.sort();
    scopes.dedup();
    scopes
}

/// Versioning scheme.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Scheme {
    /// Semantic versioning (default).
    #[default]
    Semver,
    /// Calendar versioning.
    Calver,
    /// Patch-only bumps (always increment patch, reject breaking without --force).
    Patch,
}

/// How scopes are resolved.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum ScopesConfig {
    /// No scope validation — any scope (or none) is accepted.
    #[default]
    None,
    /// Auto-discover scopes from workspace layout (`crates/*`, `packages/*`, `modules/*`).
    Auto,
    /// Explicit allowlist of scopes.
    List(Vec<String>),
}

impl Serialize for ScopesConfig {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            ScopesConfig::None => serializer.serialize_none(),
            ScopesConfig::Auto => serializer.serialize_str("auto"),
            ScopesConfig::List(list) => list.serialize(serializer),
        }
    }
}

/// Default tag template for per-package tags.
pub const DEFAULT_TAG_TEMPLATE: &str = "{name}@{version}";

/// Versioning configuration.
#[derive(Debug, Clone, Serialize)]
pub struct VersioningConfig {
    /// Tag prefix (default `"v"`).
    pub tag_prefix: String,
    /// Default pre-release tag (default `"rc"`).
    pub prerelease_tag: String,
    /// Calver format string (e.g. `"YYYY.MM.PATCH"`).
    pub calver_format: String,
    /// Tag template for per-package tags (default `"{name}@{version}"`).
    ///
    /// Supports `{name}` and `{version}` placeholders.
    pub tag_template: String,
}

impl Default for VersioningConfig {
    fn default() -> Self {
        Self {
            tag_prefix: "v".to_string(),
            prerelease_tag: "rc".to_string(),
            calver_format: standard_version::calver::DEFAULT_FORMAT.to_string(),
            tag_template: DEFAULT_TAG_TEMPLATE.to_string(),
        }
    }
}

/// Changelog-specific configuration.
#[derive(Debug, Clone, Default, Serialize)]
pub struct ChangelogConfig {
    pub title: Option<String>,
    pub sections: Option<Vec<(String, String)>>,
    pub hidden: Option<Vec<String>>,
    pub bug_url: Option<String>,
}

/// A user-defined version file entry from `[[version_files]]`.
#[derive(Debug, Clone, Default, Serialize)]
pub struct VersionFileConfig {
    /// Path to the file, relative to the repository root.
    pub path: String,
    /// Regex pattern whose first capture group contains the version string.
    pub regex: String,
}

/// Per-package configuration for monorepo workspaces.
#[derive(Debug, Clone, Default, Serialize)]
pub struct PackageConfig {
    /// Package name (used in tags and changelog headings).
    pub name: String,
    /// Path to the package root, relative to the repository root.
    pub path: String,
    /// Override the global versioning scheme for this package.
    pub scheme: Option<Scheme>,
    /// Override version files for this package.
    pub version_files: Option<Vec<VersionFileConfig>>,
    /// Override changelog configuration for this package.
    pub changelog: Option<ChangelogConfig>,
}

/// Default fallback meta-scope name (see [`ProjectConfig::default_scope`]).
pub const DEFAULT_META_SCOPE: &str = "root";

/// Project configuration loaded from `.git-std.toml`.
#[derive(Debug, Serialize)]
pub struct ProjectConfig {
    pub types: Vec<String>,
    pub scopes: ScopesConfig,
    pub strict: bool,
    pub scheme: Scheme,
    pub changelog: ChangelogConfig,
    pub versioning: VersioningConfig,
    pub version_files: Vec<VersionFileConfig>,
    /// Enable per-package monorepo versioning.
    pub monorepo: bool,
    /// Explicit package definitions (auto-discovered when empty and `monorepo = true`).
    pub packages: Vec<PackageConfig>,
    /// Branch that `git std bump` is expected to run on.
    ///
    /// When set, bumping on a different branch triggers a confirmation prompt
    /// (or an error in non-interactive mode unless `--yes` / `GIT_STD_YES=1`
    /// is supplied). Defaults to `None`, which accepts both `main` and `master`.
    pub release_branch: Option<String>,
    /// Commit types that need a footer reference (e.g. `feat`, `fix`). `--context`
    /// shows the list. No command checks it.
    pub refs_required: Vec<String>,
    /// Fallback meta-scope used when `scopes = "auto"` (or `monorepo = true`)
    /// discovery is active and there's no `origin` git remote to derive a
    /// repo name from. Defaults to `"root"`.
    pub default_scope: String,
}

impl Default for ProjectConfig {
    fn default() -> Self {
        Self {
            types: Vec::new(),
            scopes: ScopesConfig::default(),
            strict: false,
            scheme: Scheme::default(),
            changelog: ChangelogConfig::default(),
            versioning: VersioningConfig::default(),
            version_files: Vec::new(),
            monorepo: false,
            packages: Vec::new(),
            release_branch: None,
            refs_required: Vec::new(),
            default_scope: DEFAULT_META_SCOPE.to_string(),
        }
    }
}

impl ProjectConfig {
    /// Build a [`standard_changelog::ChangelogConfig`] from project settings.
    pub fn to_changelog_config(&self) -> standard_changelog::ChangelogConfig {
        let default = standard_changelog::ChangelogConfig::default();
        standard_changelog::ChangelogConfig {
            title: self.changelog.title.clone().unwrap_or(default.title),
            sections: self.changelog.sections.clone().unwrap_or(default.sections),
            hidden: self.changelog.hidden.clone().unwrap_or(default.hidden),
            bug_url: self.changelog.bug_url.clone(),
        }
    }

    /// Build a changelog config for a specific package, falling back to global.
    ///
    /// Per-package overrides (sections, hidden, title, bug_url) take precedence
    /// over global settings when present.
    pub fn to_package_changelog_config(
        &self,
        pkg_changelog: Option<&ChangelogConfig>,
    ) -> standard_changelog::ChangelogConfig {
        let global = self.to_changelog_config();
        let Some(pkg) = pkg_changelog else {
            return global;
        };
        standard_changelog::ChangelogConfig {
            title: pkg.title.clone().unwrap_or(global.title),
            sections: pkg.sections.clone().unwrap_or(global.sections),
            hidden: pkg.hidden.clone().unwrap_or(global.hidden),
            bug_url: pkg.bug_url.clone().or(global.bug_url),
        }
    }

    /// Resolve the effective scope list.
    ///
    /// Returns the explicit list, auto-discovered names, or an empty vec.
    /// When `monorepo = true`, package names are always appended to the
    /// scope list. With discovered packages, their directory names and the
    /// names of directories with version files under the four scan directories
    /// are appended as well, including with an explicit scope list.
    ///
    /// When scopes are discovered rather than explicitly listed (`scopes =
    /// "auto"`, or `monorepo = true`) and the result is non-empty, the
    /// [meta-scope](Self::meta_scope) is appended too — an escape hatch for
    /// commits that don't cleanly belong to one discovered scope (root-only
    /// changes, or changes spanning multiple packages). Outside monorepo mode,
    /// an explicit `scopes = [...]` list is used as given.
    ///
    /// When `packages` is `Some`, uses the provided list instead of discovering
    /// the packages again. The [member in the root](Self::root_member) is still
    /// read from disk.
    pub fn resolved_scopes(
        &self,
        repo_root: &Path,
        packages: Option<&[PackageConfig]>,
    ) -> Vec<String> {
        let is_auto_discovery = matches!(self.scopes, ScopesConfig::Auto) || self.monorepo;

        let mut scopes = match &self.scopes {
            ScopesConfig::None if self.monorepo => discover_scopes(repo_root),
            ScopesConfig::None => return Vec::new(),
            ScopesConfig::Auto => discover_scopes(repo_root),
            ScopesConfig::List(list) => list.clone(),
        };

        if self.monorepo {
            let owned;
            let pkgs = match packages {
                Some(p) => p,
                None => {
                    owned = self.resolved_packages(repo_root);
                    &owned
                }
            };
            let mut names: Vec<_> = pkgs.iter().map(|pkg| pkg.name.clone()).collect();
            if self.packages.is_empty() {
                names.extend(pkgs.iter().filter_map(|package| {
                    Path::new(&package.path)
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                }));
                names.extend(workspace::scanned_directory_names(repo_root));
            }
            names.extend(self.root_member(repo_root).map(|root| root.name));
            // Commits still happen in these packages.
            let excluded = self.excluded_packages(repo_root).into_iter();
            names.extend(excluded.map(|package| package.name));
            for name in names {
                if !scopes.contains(&name) {
                    scopes.push(name);
                }
            }
        }

        if is_auto_discovery && !scopes.is_empty() {
            let meta = self.meta_scope(repo_root);
            if !scopes.contains(&meta) {
                scopes.push(meta);
            }
        }

        if is_auto_discovery {
            scopes.sort();
            scopes.dedup();
        }

        scopes
    }

    /// Resolve the meta-scope: the repo name from the `origin` git remote,
    /// or [`default_scope`](Self::default_scope) when there's no remote or
    /// the URL can't be parsed.
    ///
    /// Deriving from the remote (rather than the local checkout directory
    /// name) keeps the meta-scope stable across git worktrees, which this
    /// project's own workflow relies on for feature branches.
    pub fn meta_scope(&self, repo_root: &Path) -> String {
        crate::git::repo_name_from_remote(repo_root).unwrap_or_else(|| self.default_scope.clone())
    }

    /// Resolve the effective package list.
    ///
    /// Returns explicit `[[packages]]` if non-empty, otherwise auto-discovers
    /// from workspace manifests when `monorepo = true`. Of two entries with one name and
    /// one path, only the first counts.
    pub fn resolved_packages(&self, repo_root: &Path) -> Vec<PackageConfig> {
        if !self.packages.is_empty() {
            let mut packages = self.packages.clone();
            // One package can be listed twice.
            let mut seen = std::collections::HashSet::new();
            packages.retain(|package| {
                let directory = cargo_workspace::without_dots(Path::new(&package.path));
                seen.insert((package.name.clone(), directory))
            });
            return packages;
        }
        if self.monorepo {
            discover_packages(repo_root)
        } else {
            Vec::new()
        }
    }

    /// The packages that the discovery finds but that the workspace excludes.
    pub fn excluded_packages(&self, repo_root: &Path) -> Vec<PackageConfig> {
        if self.monorepo && self.packages.is_empty() {
            workspace::discover_excluded_packages(repo_root)
        } else {
            Vec::new()
        }
    }

    /// The first manifest that is not valid and from which the discovery needs the
    /// packages or a name. `None` if the configuration lists the packages.
    pub fn invalid_manifest(&self, repo_root: &Path) -> Option<InvalidManifest> {
        if self.monorepo && self.packages.is_empty() {
            workspace::invalid_manifest(repo_root)
        } else {
            None
        }
    }

    /// The npm or Deno manifest in the root, if its list has to give the packages and gives
    /// none.
    pub fn list_without_package(&self, repo_root: &Path) -> Option<&'static str> {
        if self.monorepo && self.packages.is_empty() {
            workspace::list_without_package(repo_root)
        } else {
            None
        }
    }

    /// The package in the root, if the discovered workspace lists it as a member.
    ///
    /// It is not in [`resolved_packages`](Self::resolved_packages), but its name
    /// is a commit scope.
    pub fn root_member(&self, repo_root: &Path) -> Option<PackageConfig> {
        if self.monorepo && self.packages.is_empty() {
            workspace::discover_root_member(repo_root)
        } else {
            None
        }
    }

    /// Build a `LintConfig` for `standard_commit::lint`.
    ///
    /// Strict mode is enabled if either the `--strict` CLI flag is passed
    /// or `strict = true` is set in `.git-std.toml`.
    ///
    /// Scopes are resolved via [`resolved_scopes`](Self::resolved_scopes)
    /// (explicit list, or discovered from the workspace directory layout /
    /// monorepo packages, plus the meta-scope where applicable). A scope is
    /// only required when the resolved list is non-empty.
    pub fn to_lint_config(&self, strict: bool, repo_root: &Path) -> standard_commit::LintConfig {
        if self.strict || strict {
            let resolved = self.resolved_scopes(repo_root, None);
            let (scopes, require_scope) = if resolved.is_empty() {
                (None, false)
            } else {
                (Some(resolved), true)
            };
            // `chore(release)` is the standard commit message produced by
            // `git std bump`. Always allow it so the tool's own commits
            // pass validation regardless of the configured scope list.
            let scopes = scopes.map(|mut s| {
                if !s.iter().any(|v| v == "release") {
                    s.push("release".to_string());
                }
                s
            });
            standard_commit::LintConfig {
                types: Some(self.types.clone()),
                scopes,
                require_scope,
                ..Default::default()
            }
        } else {
            standard_commit::LintConfig::default()
        }
    }
}
