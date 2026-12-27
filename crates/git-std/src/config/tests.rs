use super::load::{DEFAULT_TYPES, UnknownKeys, default_types};
use super::{DEFAULT_TAG_TEMPLATE, ProjectConfig, Scheme, ScopesConfig, discover_scopes};

/// The configuration of a content that has no problem.
fn parse_config(content: &str) -> ProjectConfig {
    strict(content).expect("a configuration without a problem")
}

/// The configuration of a content, or its problems and unknown keys.
fn strict(content: &str) -> Result<ProjectConfig, String> {
    super::load::parse(content, UnknownKeys::Stop).map(|loaded| loaded.config)
}

/// The configuration of the directory, which has no unknown key.
fn load(dir: &std::path::Path) -> Result<ProjectConfig, String> {
    super::load::load(dir, UnknownKeys::Stop).map(|loaded| loaded.config)
}

#[test]
fn default_types_when_no_config() {
    let dir = tempfile::tempdir().unwrap();
    let config = load(dir.path()).unwrap();
    assert_eq!(config.types.len(), DEFAULT_TYPES.len());
    assert!(config.types.contains(&"feat".to_string()));
    assert_eq!(config.scopes, ScopesConfig::None);
}

#[test]
fn custom_types() {
    let config = parse_config(r#"types = ["feat", "fix", "custom"]"#);
    assert_eq!(config.types, vec!["feat", "fix", "custom"]);
}

#[test]
fn scopes_explicit_list() {
    let config = parse_config("scopes = [\"auth\", \"api\"]\n");
    assert_eq!(
        config.scopes,
        ScopesConfig::List(vec!["auth".to_string(), "api".to_string()])
    );
}

#[test]
fn scopes_auto() {
    let config = parse_config("scopes = \"auto\"\n");
    assert_eq!(config.scopes, ScopesConfig::Auto);
}

#[test]
fn no_scopes_means_none() {
    let config = parse_config(r#"types = ["feat"]"#);
    assert_eq!(config.scopes, ScopesConfig::None);
}

#[test]
fn to_lint_config_not_strict() {
    let dir = tempfile::tempdir().unwrap();
    let config = ProjectConfig {
        types: vec!["feat".into()],
        scopes: ScopesConfig::List(vec!["auth".into()]),
        ..Default::default()
    };
    let lint = config.to_lint_config(false, dir.path());
    assert!(lint.types.is_none());
    assert!(lint.scopes.is_none());
    assert!(!lint.require_scope);
}

#[test]
fn to_lint_config_strict() {
    let dir = tempfile::tempdir().unwrap();
    let config = ProjectConfig {
        types: vec!["feat".into()],
        scopes: ScopesConfig::List(vec!["auth".into()]),
        ..Default::default()
    };
    let lint = config.to_lint_config(true, dir.path());
    assert_eq!(lint.types, Some(vec!["feat".into()]));
    assert_eq!(lint.scopes, Some(vec!["auth".into(), "release".into()]));
    assert!(lint.require_scope);
}

#[test]
fn to_lint_config_strict_no_scopes() {
    let dir = tempfile::tempdir().unwrap();
    let config = ProjectConfig {
        types: vec!["feat".into()],
        scopes: ScopesConfig::None,
        ..Default::default()
    };
    let lint = config.to_lint_config(true, dir.path());
    assert!(lint.scopes.is_none());
    assert!(!lint.require_scope);
}

#[test]
fn strict_from_config() {
    let config = parse_config("strict = true\n");
    assert!(config.strict);
}

#[test]
fn strict_default_false() {
    let config = parse_config(r#"types = ["feat"]"#);
    assert!(!config.strict);
}

#[test]
fn to_lint_config_strict_from_config() {
    let dir = tempfile::tempdir().unwrap();
    let config = ProjectConfig {
        types: vec!["feat".into()],
        scopes: ScopesConfig::List(vec!["auth".into()]),
        strict: true,
        ..Default::default()
    };
    // strict=true in config, flag=false → still strict
    let lint = config.to_lint_config(false, dir.path());
    assert_eq!(lint.types, Some(vec!["feat".into()]));
    assert_eq!(lint.scopes, Some(vec!["auth".into(), "release".into()]));
    assert!(lint.require_scope);
}

#[test]
fn version_files_parsed() {
    let config = parse_config(
        r#"
[[version_files]]
path = "pom.xml"
regex = '<version>([^<]+)</version>'

[[version_files]]
path = "Chart.yaml"
regex = 'version:\s*(.+)'
"#,
    );
    assert_eq!(config.version_files.len(), 2);
    assert_eq!(config.version_files[0].path, "pom.xml");
    assert_eq!(config.version_files[0].regex, "<version>([^<]+)</version>");
    assert_eq!(config.version_files[1].path, "Chart.yaml");
}

#[test]
fn version_files_default_empty() {
    let config = parse_config(r#"types = ["feat"]"#);
    assert!(config.version_files.is_empty());
}

#[test]
fn scheme_defaults_to_semver() {
    let config = parse_config(r#"types = ["feat"]"#);
    assert_eq!(config.scheme, Scheme::Semver);
}

#[test]
fn scheme_calver_parsed() {
    let config = parse_config("scheme = \"calver\"\n");
    assert_eq!(config.scheme, Scheme::Calver);
}

#[test]
fn scheme_patch_parsed() {
    let config = parse_config("scheme = \"patch\"\n");
    assert_eq!(config.scheme, Scheme::Patch);
}

#[test]
fn scheme_unknown_is_refused() {
    let problems = strict("scheme = \"unknown\"\n").unwrap_err();
    assert!(problems.starts_with("scheme must be "), "{problems}");
}

#[test]
fn unknown_key_is_refused_or_reported() {
    let content = "strict = true\ntag_prefx = \"rel-\"\n";
    let problems = strict(content).unwrap_err();
    assert!(problems.starts_with("unknown key tag_prefx "), "{problems}");

    let loaded = super::load::parse(content, UnknownKeys::Report).unwrap();
    assert!(loaded.config.strict);
    assert_eq!(loaded.unknown_keys, Some(problems));
}

#[test]
fn invalid_value_is_refused_with_every_problem_of_the_file() {
    let content = "tag_prefx = 1\nstrict = 1\nmonorepo = 1\n";
    let all = strict(content).unwrap_err();
    assert_eq!(all.matches("; ").count(), 2, "{all}");
    assert!(all.starts_with("unknown key tag_prefx "), "{all}");
    assert!(all.ends_with("; monorepo must be a boolean, found an integer"));

    for unknown_keys in [
        UnknownKeys::Report,
        UnknownKeys::StopExceptSchemeOfVersioning,
    ] {
        let problems = super::load::parse(content, unknown_keys).err();
        assert_eq!(problems.as_ref(), Some(&all));
    }
}

#[test]
fn scheme_of_versioning_stops_only_with_stop() {
    let content = "strict = true\n[versioning]\nscheme = \"patch\"\n";
    let problems = strict(content).unwrap_err();
    assert!(problems.starts_with("versioning.scheme has no effect, "));

    for unknown_keys in [
        UnknownKeys::Report,
        UnknownKeys::StopExceptSchemeOfVersioning,
    ] {
        let loaded = super::load::parse(content, unknown_keys).unwrap();
        assert!(loaded.config.strict);
        assert_eq!(loaded.unknown_keys.as_ref(), Some(&problems));
    }

    let other = format!("{content}tag_prefx = \"rel-\"\n");
    let except_scheme = UnknownKeys::StopExceptSchemeOfVersioning;
    let Err(all) = super::load::parse(&other, except_scheme) else {
        panic!("another unknown key stops the command");
    };
    // Every problem, also the key that alone does not stop the command.
    let other_key = strict("[versioning]\ntag_prefx = 1").unwrap_err();
    assert_eq!(all, format!("{problems}; {other_key}"));
    assert!(super::load::parse(&other, UnknownKeys::Report).is_ok());
}

#[test]
fn load_names_the_file() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(".git-std.toml"), "strict = 1\n").unwrap();
    let message = load(dir.path()).unwrap_err();
    assert_eq!(
        message,
        "invalid .git-std.toml: strict must be a boolean, found an integer"
    );
}

#[test]
fn discover_scopes_from_crates() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("crates/auth")).unwrap();
    std::fs::create_dir_all(dir.path().join("crates/api")).unwrap();
    let scopes = discover_scopes(dir.path());
    assert_eq!(scopes, vec!["api", "auth"]);
}

#[test]
fn discover_scopes_from_packages_and_modules() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("packages/ui")).unwrap();
    std::fs::create_dir_all(dir.path().join("modules/core")).unwrap();
    let scopes = discover_scopes(dir.path());
    assert_eq!(scopes, vec!["core", "ui"]);
}

#[test]
fn discover_scopes_deduplicates() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("crates/shared")).unwrap();
    std::fs::create_dir_all(dir.path().join("packages/shared")).unwrap();
    let scopes = discover_scopes(dir.path());
    assert_eq!(scopes, vec!["shared"]);
}

#[test]
fn discover_scopes_ignores_files() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("crates/auth")).unwrap();
    std::fs::write(dir.path().join("crates/README.md"), "hi").unwrap();
    let scopes = discover_scopes(dir.path());
    assert_eq!(scopes, vec!["auth"]);
}

#[test]
fn discover_scopes_empty_when_no_matching_dirs() {
    let dir = tempfile::tempdir().unwrap();
    let scopes = discover_scopes(dir.path());
    assert!(scopes.is_empty());
}

#[test]
fn discover_scopes_non_standard_names() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("crates/my-crate_v2")).unwrap();
    std::fs::create_dir_all(dir.path().join("crates/123")).unwrap();
    let scopes = discover_scopes(dir.path());
    assert_eq!(scopes, vec!["123", "my-crate_v2"]);
}

#[test]
fn to_lint_config_auto_discovers_scopes() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("crates/auth")).unwrap();
    std::fs::create_dir_all(dir.path().join("crates/api")).unwrap();
    let config = ProjectConfig {
        types: vec!["feat".into()],
        scopes: ScopesConfig::Auto,
        ..Default::default()
    };
    let lint = config.to_lint_config(true, dir.path());
    // No `origin` remote in this temp dir, so the meta-scope falls back to
    // the default "root".
    assert_eq!(
        lint.scopes,
        Some(vec![
            "api".into(),
            "auth".into(),
            "root".into(),
            "release".into()
        ])
    );
    assert!(lint.require_scope);
}

#[test]
fn to_lint_config_auto_empty_workspace() {
    let dir = tempfile::tempdir().unwrap();
    let config = ProjectConfig {
        types: vec!["feat".into()],
        scopes: ScopesConfig::Auto,
        ..Default::default()
    };
    let lint = config.to_lint_config(true, dir.path());
    assert!(lint.scopes.is_none());
    assert!(!lint.require_scope);
}

#[test]
fn resolved_scopes_auto() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("packages/web")).unwrap();
    let config = ProjectConfig {
        scopes: ScopesConfig::Auto,
        ..Default::default()
    };
    // No `origin` remote in this temp dir, so the meta-scope falls back to
    // the default "root".
    assert_eq!(
        config.resolved_scopes(dir.path(), None),
        vec!["root", "web"]
    );
}

#[test]
fn resolved_scopes_list() {
    let dir = tempfile::tempdir().unwrap();
    let config = ProjectConfig {
        scopes: ScopesConfig::List(vec!["auth".into()]),
        ..Default::default()
    };
    assert_eq!(config.resolved_scopes(dir.path(), None), vec!["auth"]);
}

#[test]
fn resolved_scopes_none() {
    let dir = tempfile::tempdir().unwrap();
    let config = ProjectConfig {
        scopes: ScopesConfig::None,
        ..Default::default()
    };
    assert!(config.resolved_scopes(dir.path(), None).is_empty());
}

/// Initialize a bare git repo with an `origin` remote for meta-scope tests.
fn init_repo_with_remote(dir: &std::path::Path, remote_url: &str) {
    let run = |args: &[&str]| {
        let output = std::process::Command::new("git")
            .current_dir(dir)
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr)
        );
    };
    run(&["init"]);
    run(&["remote", "add", "origin", remote_url]);
}

#[test]
fn resolved_scopes_auto_meta_scope_from_remote() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("crates/api")).unwrap();
    init_repo_with_remote(dir.path(), "git@github.com:driftsys/git-std.git");
    let config = ProjectConfig {
        scopes: ScopesConfig::Auto,
        ..Default::default()
    };
    assert_eq!(
        config.resolved_scopes(dir.path(), None),
        vec!["api", "git-std"]
    );
}

#[test]
fn resolved_scopes_auto_meta_scope_custom_default() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("crates/api")).unwrap();
    let config = ProjectConfig {
        scopes: ScopesConfig::Auto,
        default_scope: "meta".into(),
        ..Default::default()
    };
    // No `origin` remote, so the custom `default_scope` is used.
    assert_eq!(
        config.resolved_scopes(dir.path(), None),
        vec!["api", "meta"]
    );
}

#[test]
fn resolved_scopes_auto_no_meta_scope_when_nothing_discovered() {
    let dir = tempfile::tempdir().unwrap();
    let config = ProjectConfig {
        scopes: ScopesConfig::Auto,
        ..Default::default()
    };
    assert!(config.resolved_scopes(dir.path(), None).is_empty());
}

#[test]
fn resolved_scopes_list_never_gets_meta_scope() {
    let dir = tempfile::tempdir().unwrap();
    init_repo_with_remote(dir.path(), "git@github.com:driftsys/git-std.git");
    let config = ProjectConfig {
        scopes: ScopesConfig::List(vec!["auth".into()]),
        ..Default::default()
    };
    // Explicit lists are already curated — no implicit meta-scope injection.
    assert_eq!(config.resolved_scopes(dir.path(), None), vec!["auth"]);
}

#[test]
fn meta_scope_prefers_remote_over_default_scope() {
    let dir = tempfile::tempdir().unwrap();
    init_repo_with_remote(dir.path(), "https://github.com/driftsys/git-std");
    let config = ProjectConfig {
        default_scope: "meta".into(),
        ..Default::default()
    };
    assert_eq!(config.meta_scope(dir.path()), "git-std");
}

#[test]
fn meta_scope_falls_back_to_default_scope_without_remote() {
    let dir = tempfile::tempdir().unwrap();
    let config = ProjectConfig {
        default_scope: "meta".into(),
        ..Default::default()
    };
    assert_eq!(config.meta_scope(dir.path()), "meta");
}

#[test]
fn default_scope_defaults_to_root() {
    let config = ProjectConfig::default();
    assert_eq!(config.default_scope, "root");
}

#[test]
fn default_scope_parsed_from_config() {
    let config = parse_config("default_scope = \"meta\"\n");
    assert_eq!(config.default_scope, "meta");
}

#[test]
fn calver_format_default() {
    let config = parse_config(r#"types = ["feat"]"#);
    assert_eq!(
        config.versioning.calver_format,
        standard_version::calver::DEFAULT_FORMAT
    );
}

#[test]
fn calver_format_custom() {
    let config = parse_config(
        r#"
[versioning]
calver_format = "YYYY.0M.PATCH"
"#,
    );
    assert_eq!(config.versioning.calver_format, "YYYY.0M.PATCH");
}

#[test]
fn calver_format_valid_no_fallback() {
    let config = parse_config(
        r#"
scheme = "calver"

[versioning]
calver_format = "YYYY.0M.PATCH"
"#,
    );
    assert_eq!(config.scheme, Scheme::Calver);
    assert_eq!(config.versioning.calver_format, "YYYY.0M.PATCH");
}

#[test]
fn calver_format_invalid_is_refused() {
    let content = "scheme = \"calver\"\n\n[versioning]\ncalver_format = \"YYYY.INVALID\"\n";
    let problems = strict(content).unwrap_err();
    assert!(
        problems.starts_with("versioning.calver_format "),
        "{problems}"
    );
}

#[test]
fn calver_format_yy_0m_patch() {
    let fmt = "YY.0M.PATCH";
    assert!(standard_version::calver::validate_format(fmt).is_ok());
    let config = parse_config(&format!("[versioning]\ncalver_format = \"{fmt}\"\n"));
    assert_eq!(config.versioning.calver_format, fmt);
}

#[test]
fn calver_format_yyyy_ww_patch() {
    let fmt = "YYYY.WW.PATCH";
    assert!(standard_version::calver::validate_format(fmt).is_ok());
    let config = parse_config(&format!("[versioning]\ncalver_format = \"{fmt}\"\n"));
    assert_eq!(config.versioning.calver_format, fmt);
}

#[test]
fn calver_tokens_yy() {
    assert!(standard_version::calver::validate_format("YY.PATCH").is_ok());
}

#[test]
fn calver_tokens_0m() {
    assert!(standard_version::calver::validate_format("YYYY.0M.PATCH").is_ok());
}

#[test]
fn calver_tokens_dd() {
    assert!(standard_version::calver::validate_format("YYYY.MM.DD.PATCH").is_ok());
}

#[test]
fn calver_tokens_ww() {
    assert!(standard_version::calver::validate_format("YY.WW.PATCH").is_ok());
}

#[test]
fn version_files_with_regex_pattern() {
    let config = parse_config(
        r#"
[[version_files]]
path = "build.gradle"
regex = 'version\s*=\s*"([^"]+)"'

[[version_files]]
path = "setup.py"
regex = 'version="([^"]+)"'
"#,
    );
    assert_eq!(config.version_files.len(), 2);
    assert_eq!(config.version_files[0].path, "build.gradle");
    assert!(config.version_files[0].regex.contains("version"));
    assert_eq!(config.version_files[1].path, "setup.py");
}

#[test]
fn version_files_missing_path_refused() {
    let content = "[[version_files]]\nregex = 'version=\"([^\"]+)\"'\n";
    let problems = strict(content).unwrap_err();
    assert_eq!(problems, "version_files[1].path is required");
}

#[test]
fn changelog_hidden_types() {
    let config = parse_config(
        r#"
[changelog]
hidden = ["chore", "ci", "test"]
"#,
    );
    assert_eq!(
        config.changelog.hidden,
        Some(vec![
            "chore".to_string(),
            "ci".to_string(),
            "test".to_string()
        ])
    );
}

#[test]
fn changelog_hidden_default_none() {
    let config = parse_config(r#"types = ["feat"]"#);
    assert!(config.changelog.hidden.is_none());
}

#[test]
fn empty_toml_uses_defaults() {
    let config = parse_config("");
    assert_eq!(config.types.len(), DEFAULT_TYPES.len());
    assert_eq!(config.scopes, ScopesConfig::None);
    assert!(!config.strict);
    assert_eq!(config.scheme, Scheme::Semver);
    assert!(config.version_files.is_empty());
    assert!(config.changelog.hidden.is_none());
}

#[test]
fn malformed_toml_is_an_error() {
    let error = strict("{{invalid toml content!!");
    assert!(error.is_err());
}

#[test]
fn scheme_semver_explicit() {
    let config = parse_config("scheme = \"semver\"\n");
    assert_eq!(config.scheme, Scheme::Semver);
}

#[test]
fn non_calver_scheme_ignores_invalid_format() {
    let config = parse_config(
        r#"
scheme = "semver"

[versioning]
calver_format = "YYYY.INVALID"
"#,
    );
    assert_eq!(config.scheme, Scheme::Semver);
    // Invalid format is kept as-is because scheme is not calver.
    assert_eq!(config.versioning.calver_format, "YYYY.INVALID");
}

#[test]
fn release_scope_always_allowed_with_explicit_list() {
    let dir = tempfile::tempdir().unwrap();
    let config = ProjectConfig {
        types: vec!["feat".into()],
        scopes: ScopesConfig::List(vec!["api".into()]),
        ..Default::default()
    };
    let lint = config.to_lint_config(true, dir.path());
    let scopes = lint.scopes.unwrap();
    assert!(scopes.contains(&"release".to_string()));
}

#[test]
fn release_scope_not_duplicated_when_already_present() {
    let dir = tempfile::tempdir().unwrap();
    let config = ProjectConfig {
        types: vec!["feat".into()],
        scopes: ScopesConfig::List(vec!["release".into(), "api".into()]),
        ..Default::default()
    };
    let lint = config.to_lint_config(true, dir.path());
    let count = lint
        .scopes
        .unwrap()
        .iter()
        .filter(|s| *s == "release")
        .count();
    assert_eq!(count, 1);
}

#[test]
fn default_types_function_returns_all_types() {
    let types = default_types();
    assert_eq!(types.len(), DEFAULT_TYPES.len());
    for t in DEFAULT_TYPES {
        assert!(types.contains(&t.to_string()));
    }
}

// ── monorepo ────────────────────────────────────────────────

#[test]
fn monorepo_default_false() {
    let config = parse_config(r#"types = ["feat"]"#);
    assert!(!config.monorepo);
}

#[test]
fn monorepo_true_parsed() {
    let config = parse_config("monorepo = true\n");
    assert!(config.monorepo);
}

#[test]
fn monorepo_false_explicit() {
    let config = parse_config("monorepo = false\n");
    assert!(!config.monorepo);
}

#[test]
fn monorepo_missing_defaults_false() {
    let dir = tempfile::tempdir().unwrap();
    let config = load(dir.path()).unwrap();
    assert!(!config.monorepo);
}

// ── packages ────────────────────────────────────────────────

#[test]
fn packages_default_empty() {
    let config = parse_config(r#"types = ["feat"]"#);
    assert!(config.packages.is_empty());
}

#[test]
fn packages_parsed_with_name_and_path() {
    let config = parse_config(
        r#"
[[packages]]
name = "core"
path = "crates/core"

[[packages]]
name = "cli"
path = "crates/cli"
"#,
    );
    assert_eq!(config.packages.len(), 2);
    assert_eq!(config.packages[0].name, "core");
    assert_eq!(config.packages[0].path, "crates/core");
    assert_eq!(config.packages[1].name, "cli");
    assert_eq!(config.packages[1].path, "crates/cli");
}

#[test]
fn packages_with_scheme_override() {
    let config = parse_config(
        r#"
[[packages]]
name = "core"
path = "crates/core"
scheme = "patch"
"#,
    );
    assert_eq!(config.packages.len(), 1);
    assert_eq!(config.packages[0].scheme, Some(Scheme::Patch));
}

#[test]
fn packages_with_version_files_override() {
    let config = parse_config(
        r#"
[[packages]]
name = "core"
path = "crates/core"

[[packages.version_files]]
path = "version.txt"
regex = '(\d+\.\d+\.\d+)'
"#,
    );
    assert_eq!(config.packages.len(), 1);
    let vf = config.packages[0].version_files.as_ref().unwrap();
    assert_eq!(vf.len(), 1);
    assert_eq!(vf[0].path, "version.txt");
}

#[test]
fn packages_with_changelog_override() {
    let config = parse_config(
        r#"
[[packages]]
name = "core"
path = "crates/core"

[packages.changelog]
title = "Core Changelog"
hidden = ["chore"]
"#,
    );
    assert_eq!(config.packages.len(), 1);
    let cl = config.packages[0].changelog.as_ref().unwrap();
    assert_eq!(cl.title, Some("Core Changelog".to_string()));
    assert_eq!(cl.hidden, Some(vec!["chore".to_string()]));
}

#[test]
fn packages_missing_name_refused() {
    let problems = strict("[[packages]]\npath = \"crates/core\"\n");
    assert_eq!(problems.unwrap_err(), "packages[1].name is required");
}

#[test]
fn packages_missing_path_refused() {
    let problems = strict("[[packages]]\nname = \"core\"\n");
    assert_eq!(problems.unwrap_err(), "packages[1].path is required");
}

#[test]
fn packages_no_overrides_uses_none() {
    let config = parse_config(
        r#"
[[packages]]
name = "core"
path = "crates/core"
"#,
    );
    assert_eq!(config.packages[0].scheme, None);
    assert!(config.packages[0].version_files.is_none());
    assert!(config.packages[0].changelog.is_none());
}

// ── tag_template ────────────────────────────────────────────

#[test]
fn tag_template_default() {
    let config = parse_config(r#"types = ["feat"]"#);
    assert_eq!(config.versioning.tag_template, DEFAULT_TAG_TEMPLATE);
}

#[test]
fn tag_template_custom() {
    let config = parse_config(
        r#"
[versioning]
tag_template = "{name}/v{version}"
"#,
    );
    assert_eq!(config.versioning.tag_template, "{name}/v{version}");
}

#[test]
fn tag_template_with_other_versioning_fields() {
    let config = parse_config(
        r#"
[versioning]
tag_prefix = "v"
tag_template = "@{name}@{version}"
"#,
    );
    assert_eq!(config.versioning.tag_prefix, "v");
    assert_eq!(config.versioning.tag_template, "@{name}@{version}");
}

// ── full monorepo config ────────────────────────────────────

#[test]
fn full_monorepo_config() {
    let config = parse_config(
        r#"
monorepo = true
scheme = "semver"
strict = true
scopes = "auto"

[versioning]
tag_template = "{name}@{version}"

[[packages]]
name = "standard-commit"
path = "crates/standard-commit"

[[packages]]
name = "standard-version"
path = "crates/standard-version"
scheme = "patch"
"#,
    );
    assert!(config.monorepo);
    assert_eq!(config.scheme, Scheme::Semver);
    assert!(config.strict);
    assert_eq!(config.scopes, ScopesConfig::Auto);
    assert_eq!(config.versioning.tag_template, "{name}@{version}");
    assert_eq!(config.packages.len(), 2);
    assert_eq!(config.packages[0].name, "standard-commit");
    assert_eq!(config.packages[0].scheme, None);
    assert_eq!(config.packages[1].name, "standard-version");
    assert_eq!(config.packages[1].scheme, Some(Scheme::Patch));
}

#[test]
fn the_line_ends_of_a_changelog_title_are_normalized() {
    let config = parse_config("[changelog]\r\ntitle = \"\"\"\r\nA\r\n\r\nB\r\n\"\"\"\r\n");
    assert_eq!(config.changelog.title.as_deref(), Some("A\n\nB"));
}
