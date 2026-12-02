//! Tests for assembling a commit from prompt answers.

use crate::cli::commit::assemble::{PromptAnswers, build_commit};

#[test]
fn minimal_commit() {
    let answers = PromptAnswers {
        commit_type: "feat".into(),
        scope: None,
        description: "add login".into(),
        body: None,
        breaking: None,
        refs: vec![],
        extra_footers: vec![],
    };
    let commit = build_commit(answers);
    assert_eq!(commit.r#type, "feat");
    assert_eq!(commit.description, "add login");
    assert!(commit.scope.is_none());
    assert!(!commit.is_breaking);
    assert!(commit.footers.is_empty());
}

#[test]
fn with_scope() {
    let answers = PromptAnswers {
        commit_type: "fix".into(),
        scope: Some("auth".into()),
        description: "handle tokens".into(),
        body: None,
        breaking: None,
        refs: vec![],
        extra_footers: vec![],
    };
    let commit = build_commit(answers);
    assert_eq!(commit.scope.as_deref(), Some("auth"));
}

#[test]
fn with_body() {
    let answers = PromptAnswers {
        commit_type: "feat".into(),
        scope: None,
        description: "add PKCE".into(),
        body: Some("Full PKCE flow.".into()),
        breaking: None,
        refs: vec![],
        extra_footers: vec![],
    };
    let commit = build_commit(answers);
    assert_eq!(commit.body.as_deref(), Some("Full PKCE flow."));
}

#[test]
fn breaking_change_sets_flag_and_footer() {
    let answers = PromptAnswers {
        commit_type: "feat".into(),
        scope: None,
        description: "remove legacy API".into(),
        body: None,
        breaking: Some("removed v1 endpoints".into()),
        refs: vec![],
        extra_footers: vec![],
    };
    let commit = build_commit(answers);
    assert!(commit.is_breaking);
    assert_eq!(commit.footers.len(), 1);
    assert_eq!(commit.footers[0].token, "BREAKING CHANGE");
    assert_eq!(commit.footers[0].value, "removed v1 endpoints");
}

#[test]
fn refs_joined_as_single_footer() {
    let answers = PromptAnswers {
        commit_type: "fix".into(),
        scope: None,
        description: "fix bug".into(),
        body: None,
        breaking: None,
        refs: vec!["#42".into(), "#15".into()],
        extra_footers: vec![],
    };
    let commit = build_commit(answers);
    assert_eq!(commit.footers.len(), 1);
    assert_eq!(commit.footers[0].token, "Refs");
    assert_eq!(commit.footers[0].value, "#42, #15");
}

#[test]
fn breaking_and_refs_produce_two_footers() {
    let answers = PromptAnswers {
        commit_type: "feat".into(),
        scope: Some("api".into()),
        description: "new auth".into(),
        body: Some("Rewrote auth.".into()),
        breaking: Some("changed token format".into()),
        refs: vec!["#10".into()],
        extra_footers: vec![],
    };
    let commit = build_commit(answers);
    assert!(commit.is_breaking);
    assert_eq!(commit.footers.len(), 2);
    assert_eq!(commit.footers[0].token, "BREAKING CHANGE");
    assert_eq!(commit.footers[1].token, "Refs");
    assert_eq!(commit.footers[1].value, "#10");
}

#[test]
fn no_breaking_no_flag() {
    let answers = PromptAnswers {
        commit_type: "chore".into(),
        scope: None,
        description: "update deps".into(),
        body: None,
        breaking: None,
        refs: vec![],
        extra_footers: vec![],
    };
    let commit = build_commit(answers);
    assert!(!commit.is_breaking);
}

#[test]
fn formatted_message_roundtrips() {
    let answers = PromptAnswers {
        commit_type: "feat".into(),
        scope: Some("auth".into()),
        description: "add OAuth2 PKCE flow".into(),
        body: None,
        breaking: None,
        refs: vec![],
        extra_footers: vec![],
    };
    let commit = build_commit(answers);
    let message = standard_commit::format(&commit);
    assert!(standard_commit::parse(&message).is_ok());
    assert_eq!(message, "feat(auth): add OAuth2 PKCE flow");
}

#[test]
fn extra_footers_added_to_commit() {
    let answers = PromptAnswers {
        commit_type: "feat".into(),
        scope: None,
        description: "add login".into(),
        body: None,
        breaking: None,
        refs: vec![],
        extra_footers: vec!["Co-authored-by: Alice <a@b.com>".into()],
    };
    let commit = build_commit(answers);
    assert_eq!(commit.footers.len(), 1);
    assert_eq!(commit.footers[0].token, "Co-authored-by");
    assert_eq!(commit.footers[0].value, "Alice <a@b.com>");
}

#[test]
fn multiple_extra_footers() {
    let answers = PromptAnswers {
        commit_type: "feat".into(),
        scope: None,
        description: "new api".into(),
        body: None,
        breaking: None,
        refs: vec![],
        extra_footers: vec![
            "Co-authored-by: Alice <a@b.com>".into(),
            "Reviewed-by: Carol <c@d.com>".into(),
        ],
    };
    let commit = build_commit(answers);
    assert_eq!(commit.footers.len(), 2);
    assert_eq!(commit.footers[0].token, "Co-authored-by");
    assert_eq!(commit.footers[1].token, "Reviewed-by");
}

#[test]
fn extra_footers_combined_with_breaking_and_refs() {
    let answers = PromptAnswers {
        commit_type: "feat".into(),
        scope: None,
        description: "new api".into(),
        body: None,
        breaking: Some("removed old endpoints".into()),
        refs: vec!["#42".into()],
        extra_footers: vec!["Signed-off-by: Test <test@test.com>".into()],
    };
    let commit = build_commit(answers);
    assert_eq!(commit.footers.len(), 3);
    assert_eq!(commit.footers[0].token, "BREAKING CHANGE");
    assert_eq!(commit.footers[1].token, "Refs");
    assert_eq!(commit.footers[2].token, "Signed-off-by");
}

#[test]
fn extra_footers_roundtrip_through_format_and_parse() {
    let answers = PromptAnswers {
        commit_type: "fix".into(),
        scope: None,
        description: "fix crash".into(),
        body: None,
        breaking: None,
        refs: vec![],
        extra_footers: vec!["Signed-off-by: Test <test@test.com>".into()],
    };
    let commit = build_commit(answers);
    let message = standard_commit::format(&commit);
    let parsed = standard_commit::parse(&message).unwrap();
    assert_eq!(parsed.footers.len(), 1);
    assert_eq!(parsed.footers[0].token, "Signed-off-by");
    assert_eq!(parsed.footers[0].value, "Test <test@test.com>");
}
