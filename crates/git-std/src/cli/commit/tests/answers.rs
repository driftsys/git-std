//! Tests for gathering answers from flags and config.

use crate::cli::commit::CommitOptions;
use crate::cli::commit::assemble::gather_answers;
use crate::config::{ProjectConfig, ScopesConfig};

#[test]
fn gather_answers_fully_non_interactive() {
    let config = ProjectConfig {
        types: vec!["feat".into(), "fix".into()],
        scopes: ScopesConfig::None,
        strict: false,
        ..Default::default()
    };
    let opts = CommitOptions {
        commit_type: Some("feat".into()),
        scope: Some("auth".into()),
        message: Some("add login".into()),
        body: None,
        breaking: Some("removed old flow".into()),
        dry_run: false,
        amend: false,
        allow_empty: false,
        sign: false,
        all: false,
        footer: vec![],
        signoff: false,
    };
    let answers = gather_answers(&config, &opts).unwrap();
    assert_eq!(answers.commit_type, "feat");
    assert_eq!(answers.scope.as_deref(), Some("auth"));
    assert_eq!(answers.description, "add login");
    assert!(answers.body.is_none());
    assert_eq!(answers.breaking.as_deref(), Some("removed old flow"));
    assert!(answers.refs.is_empty());
}

#[test]
fn gather_answers_with_body_flag() {
    let config = ProjectConfig {
        types: vec!["feat".into()],
        scopes: ScopesConfig::None,
        strict: false,
        ..Default::default()
    };
    let opts = CommitOptions {
        commit_type: Some("feat".into()),
        scope: None,
        message: Some("add PKCE".into()),
        body: Some("Full PKCE flow for OAuth2.".into()),
        breaking: None,
        dry_run: false,
        amend: false,
        allow_empty: false,
        sign: false,
        all: false,
        footer: vec![],
        signoff: false,
    };
    let answers = gather_answers(&config, &opts).unwrap();
    assert_eq!(answers.body.as_deref(), Some("Full PKCE flow for OAuth2."));
}

#[test]
fn gather_answers_minimal_non_interactive() {
    let config = ProjectConfig {
        types: vec!["feat".into()],
        scopes: ScopesConfig::None,
        strict: false,
        ..Default::default()
    };
    let opts = CommitOptions {
        commit_type: Some("feat".into()),
        scope: None,
        message: Some("add login".into()),
        body: None,
        breaking: None,
        dry_run: false,
        amend: false,
        allow_empty: false,
        sign: false,
        all: false,
        footer: vec![],
        signoff: false,
    };
    let answers = gather_answers(&config, &opts).unwrap();
    assert_eq!(answers.commit_type, "feat");
    assert!(answers.scope.is_none());
    assert_eq!(answers.description, "add login");
    assert!(answers.breaking.is_none());
}

#[test]
fn gather_answers_scope_required_in_strict_mode() {
    // strict = true + auto scopes + no --scope flag -> non-interactive path skips scope
    // The prompt path can't be unit-tested (requires TTY), but we verify that
    // fully-non-interactive mode with no scope provided and strict=true still works
    // when scope is passed explicitly via flag.
    let config = ProjectConfig {
        types: vec!["feat".into()],
        scopes: ScopesConfig::Auto,
        strict: true,
        ..Default::default()
    };
    let opts = CommitOptions {
        commit_type: Some("feat".into()),
        scope: Some("git-std".into()),
        message: Some("add feature".into()),
        body: None,
        breaking: None,
        dry_run: false,
        amend: false,
        allow_empty: false,
        sign: false,
        all: false,
        footer: vec![],
        signoff: false,
    };
    let answers = gather_answers(&config, &opts).unwrap();
    assert_eq!(answers.scope.as_deref(), Some("git-std"));
}

#[test]
fn gather_answers_with_footer_flags() {
    let config = ProjectConfig {
        types: vec!["feat".into()],
        scopes: ScopesConfig::None,
        strict: false,
        ..Default::default()
    };
    let opts = CommitOptions {
        commit_type: Some("feat".into()),
        scope: None,
        message: Some("add login".into()),
        body: None,
        breaking: None,
        dry_run: false,
        amend: false,
        allow_empty: false,
        sign: false,
        all: false,
        footer: vec!["Co-authored-by: Alice <a@b.com>".into()],
        signoff: false,
    };
    let answers = gather_answers(&config, &opts).unwrap();
    assert_eq!(answers.extra_footers.len(), 1);
    assert_eq!(answers.extra_footers[0], "Co-authored-by: Alice <a@b.com>");
}
