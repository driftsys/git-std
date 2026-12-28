//! Tag refuses a custom version pattern that cannot select a file.
mod release_support;
mod tag_support;

use release_support::{refusal, release};

fn assert_missing_source(pattern: &str) {
    let config = format!("version_files=[{{path='{pattern}', regex='(.*)'}}]\n");
    let repo = release(
        &config,
        &[("docs/v.txt", "1.0.0\n")],
        "chore(release): 1.1.0",
    );

    let error = refusal(repo.path());
    assert!(error.contains("missing version source"), "{error}");
}

#[test]
fn a_final_recursive_wildcard_is_refused() {
    assert_missing_source("docs/**");
}

#[test]
fn a_trailing_slash_after_a_wildcard_is_refused() {
    assert_missing_source("docs/*/");
}

#[test]
fn a_literal_path_with_a_trailing_slash_is_refused() {
    assert_missing_source("docs/");
}
