use super::*;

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
