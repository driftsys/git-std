use std::io::ErrorKind;
use std::path::Path;

use super::check::{Problem, problems};
use super::{
    ChangelogConfig, DEFAULT_META_SCOPE, PackageConfig, ProjectConfig, Scheme, ScopesConfig,
    VersionFileConfig, VersioningConfig,
};

/// Config filename.
const CONFIG_FILE: &str = ".git-std.toml";

/// Default conventional commit types used when `.git-std.toml` has no `types` list.
pub(crate) const DEFAULT_TYPES: &[&str] = &[
    "feat", "fix", "docs", "style", "refactor", "perf", "test", "chore", "ci", "build", "revert",
];

pub(crate) fn default_types() -> Vec<String> {
    DEFAULT_TYPES.iter().map(|t| (*t).to_string()).collect()
}

/// What a command does with a key of the file that git-std does not know.
#[derive(Clone, Copy, PartialEq)]
pub enum UnknownKeys {
    /// The command cannot use the file.
    Stop,
    /// As `Stop`, except for `scheme` in `[versioning]`, which older versions
    /// wrote: the caller reports this key.
    StopExceptSchemeOfVersioning,
    /// The command uses the rest of the file, and the caller reports the keys.
    Report,
}

/// The configuration of a file, with what the caller must report.
pub struct Loaded {
    /// The configuration.
    pub config: ProjectConfig,
    /// The keys of the file that have no effect, as one text, if there are
    /// some and the command does not stop for them.
    pub unknown_keys: Option<String>,
    /// The content of the file.
    pub(crate) table: toml::Table,
}

/// Load configuration from `.git-std.toml` in the given directory, or return
/// the defaults if there is no file.
///
/// Fails, with a message that names the file, if the file cannot be read, is
/// not valid TOML, or has a value that git-std cannot use. Except with
/// `UnknownKeys::Report`, it also fails for a key that git-std does not know.
pub fn load(dir: &Path, unknown_keys: UnknownKeys) -> Result<Loaded, String> {
    match read(dir)? {
        Some(content) => {
            parse(&content, unknown_keys).map_err(|e| format!("invalid {CONFIG_FILE}: {e}"))
        }
        None => Ok(Loaded {
            config: default_config(),
            unknown_keys: None,
            table: toml::Table::new(),
        }),
    }
}

/// The content of `.git-std.toml`, or `None` if there is no file.
///
/// A link without a target is not the same as no file: it is an error.
pub(crate) fn read(dir: &Path) -> Result<Option<String>, String> {
    let path = dir.join(CONFIG_FILE);
    match std::fs::read_to_string(&path) {
        Ok(content) => Ok(Some(content)),
        Err(e) if e.kind() == ErrorKind::NotFound && path.symlink_metadata().is_err() => Ok(None),
        Err(e) if e.kind() == ErrorKind::NotFound => Err(format!(
            "cannot read {CONFIG_FILE}: it is a link without a target"
        )),
        Err(e) => Err(format!("cannot read {CONFIG_FILE}: {e}")),
    }
}

/// The configuration of `content`. If a problem stops the command, the error
/// is every problem of the content, without the name of the file.
pub(crate) fn parse(content: &str, unknown_keys: UnknownKeys) -> Result<Loaded, String> {
    let table: toml::Table = content
        .parse()
        .map_err(|e: toml::de::Error| e.to_string())?;
    let problems = problems(&table);
    let stops = |problem: &Problem| match problem {
        Problem::Invalid(_) => true,
        Problem::UnknownKey(_) => unknown_keys != UnknownKeys::Report,
        Problem::SchemeOfVersioning(_) => unknown_keys == UnknownKeys::Stop,
    };
    if problems.iter().any(stops) {
        return Err(joined(&problems));
    }
    Ok(Loaded {
        config: build_config(&table),
        unknown_keys: (!problems.is_empty()).then(|| joined(&problems)),
        table,
    })
}

fn joined(problems: &[Problem]) -> String {
    let texts: Vec<String> = problems.iter().map(Problem::to_string).collect();
    texts.join("; ")
}

/// The configuration of a project without `.git-std.toml`.
pub(crate) fn default_config() -> ProjectConfig {
    ProjectConfig {
        types: default_types(),
        scopes: ScopesConfig::None,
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

fn build_config(table: &toml::Table) -> ProjectConfig {
    let types = match table.get("types").and_then(|v| v.as_array()) {
        Some(arr) => {
            let parsed: Vec<String> = arr
                .iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect();
            if parsed.is_empty() {
                default_types()
            } else {
                parsed
            }
        }
        None => default_types(),
    };

    let scopes = match table.get("scopes") {
        Some(toml::Value::String(s)) if s == "auto" => ScopesConfig::Auto,
        Some(toml::Value::Array(arr)) => {
            let list: Vec<String> = arr
                .iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect();
            if list.is_empty() {
                ScopesConfig::None
            } else {
                ScopesConfig::List(list)
            }
        }
        _ => ScopesConfig::None,
    };

    let strict = table
        .get("strict")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    let scheme = match table.get("scheme").and_then(|v| v.as_str()) {
        Some("calver") => Scheme::Calver,
        Some("patch") => Scheme::Patch,
        _ => Scheme::Semver,
    };

    let changelog = parse_changelog_config(table);
    let versioning = parse_versioning_config(table);
    let version_files = parse_version_files(table);
    let monorepo = table
        .get("monorepo")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let packages = parse_packages(table);
    let release_branch = table
        .get("release_branch")
        .and_then(|v| v.as_str())
        .map(String::from);
    let refs_required = match table.get("refs_required").and_then(|v| v.as_array()) {
        Some(arr) => arr
            .iter()
            .filter_map(|v| v.as_str().map(String::from))
            .collect(),
        None => Vec::new(),
    };
    let default_scope = table
        .get("default_scope")
        .and_then(|v| v.as_str())
        .map(String::from)
        .unwrap_or_else(|| DEFAULT_META_SCOPE.to_string());

    ProjectConfig {
        types,
        scopes,
        strict,
        scheme,
        changelog,
        versioning,
        version_files,
        monorepo,
        packages,
        release_branch,
        refs_required,
        default_scope,
    }
}

fn parse_versioning_config(table: &toml::Table) -> VersioningConfig {
    let versioning_table = match table.get("versioning").and_then(|v| v.as_table()) {
        Some(t) => t,
        None => return VersioningConfig::default(),
    };

    let defaults = VersioningConfig::default();

    let tag_prefix = versioning_table
        .get("tag_prefix")
        .and_then(|v| v.as_str())
        .map(String::from)
        .unwrap_or(defaults.tag_prefix);

    let prerelease_tag = versioning_table
        .get("prerelease_tag")
        .and_then(|v| v.as_str())
        .map(String::from)
        .unwrap_or(defaults.prerelease_tag);

    let calver_format = versioning_table
        .get("calver_format")
        .and_then(|v| v.as_str())
        .map(String::from)
        .unwrap_or(defaults.calver_format);

    let tag_template = versioning_table
        .get("tag_template")
        .and_then(|v| v.as_str())
        .map(String::from)
        .unwrap_or(defaults.tag_template);

    VersioningConfig {
        tag_prefix,
        prerelease_tag,
        calver_format,
        tag_template,
    }
}

fn parse_version_files(table: &toml::Table) -> Vec<VersionFileConfig> {
    let Some(arr) = table.get("version_files").and_then(|v| v.as_array()) else {
        return Vec::new();
    };

    arr.iter()
        .filter_map(|entry| {
            let t = entry.as_table()?;
            let path = t.get("path")?.as_str()?.to_string();
            let regex = t.get("regex")?.as_str()?.to_string();
            Some(VersionFileConfig { path, regex })
        })
        .collect()
}

fn parse_packages(table: &toml::Table) -> Vec<PackageConfig> {
    let Some(arr) = table.get("packages").and_then(|v| v.as_array()) else {
        return Vec::new();
    };

    arr.iter()
        .filter_map(|entry| {
            let t = entry.as_table()?;
            let name = t.get("name")?.as_str()?.to_string();
            let path = t.get("path")?.as_str()?.to_string();

            let scheme = t.get("scheme").and_then(|v| v.as_str()).map(|s| match s {
                "calver" => Scheme::Calver,
                "patch" => Scheme::Patch,
                _ => Scheme::Semver,
            });

            let version_files = t.get("version_files").and_then(|v| v.as_array()).map(|a| {
                a.iter()
                    .filter_map(|entry| {
                        let t = entry.as_table()?;
                        let path = t.get("path")?.as_str()?.to_string();
                        let regex = t.get("regex")?.as_str()?.to_string();
                        Some(VersionFileConfig { path, regex })
                    })
                    .collect()
            });

            let changelog = t
                .get("changelog")
                .and_then(|v| v.as_table())
                .map(parse_changelog_from_table);

            Some(PackageConfig {
                name,
                path,
                scheme,
                version_files,
                changelog,
            })
        })
        .collect()
}

fn parse_changelog_from_table(table: &toml::Table) -> ChangelogConfig {
    let title = table
        .get("title")
        .and_then(|v| v.as_str())
        .map(|title| title.trim().replace("\r\n", "\n"));

    let hidden = table.get("hidden").and_then(|v| v.as_array()).map(|arr| {
        arr.iter()
            .filter_map(|v| v.as_str().map(String::from))
            .collect()
    });

    let bug_url = table
        .get("bug_url")
        .and_then(|v| v.as_str())
        .map(String::from);

    let sections = table.get("sections").and_then(|v| v.as_table()).map(|t| {
        t.iter()
            .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
            .collect()
    });

    ChangelogConfig {
        title,
        sections,
        hidden,
        bug_url,
    }
}

fn parse_changelog_config(table: &toml::Table) -> ChangelogConfig {
    match table.get("changelog").and_then(|v| v.as_table()) {
        Some(t) => parse_changelog_from_table(t),
        None => ChangelogConfig::default(),
    }
}
