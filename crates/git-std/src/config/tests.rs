mod directory_scopes;
mod lint;
mod monorepo;
mod scopes;
mod versioning;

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
fn the_line_ends_of_a_changelog_title_are_normalized() {
    let config = parse_config("[changelog]\r\ntitle = \"\"\"\r\nA\r\n\r\nB\r\n\"\"\"\r\n");
    assert_eq!(config.changelog.title.as_deref(), Some("A\n\nB"));
}
