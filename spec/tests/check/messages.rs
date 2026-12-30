use super::{TestRepo, workspace_git_std_version, workspace_root};
#[path = "../../support/text.rs"]
mod text;
use snapbox::cmd::Command;
use text::assert_text;

// These tests run in an empty directory, without the configuration of this
// repository.

#[test]
fn lint_format_json() {
    let dir = tempfile::tempdir().unwrap();
    let config = snapbox::Assert::new().action_env(snapbox::assert::DEFAULT_ACTION_ENV);
    let mut substitutions = config.redactions().clone();
    substitutions
        .insert("[VERSION]", workspace_git_std_version(&workspace_root()))
        .unwrap();
    assert_text(
        Command::new(TestRepo::bin_path())
            .args(["lint", "--format", "json", "feat: add login"])
            .current_dir(dir.path())
            .with_assert(config.redact_with(substitutions)),
    )
    .success()
    .stdout_eq(snapbox::file!["../cmd/lint/format_json.stdout"]);
}

#[test]
fn lint_invalid_message() {
    let dir = tempfile::tempdir().unwrap();
    let result = assert_text(
        Command::new(TestRepo::bin_path())
            .args(["lint", "bad message"])
            .current_dir(dir.path()),
    )
    .failure()
    .stderr_eq(snapbox::file!["../cmd/lint/invalid_message.stderr"]);
    assert!(
        result.get_output().status.code().is_some(),
        "lint was interrupted"
    );
}

#[test]
fn lint_stdin_message() {
    let dir = tempfile::tempdir().unwrap();
    assert_text(
        Command::new(TestRepo::bin_path())
            .args(["lint", "-"])
            .current_dir(dir.path())
            .stdin("feat: add login\n"),
    )
    .success();
}

#[test]
fn lint_text_after_dashes() {
    let dir = tempfile::tempdir().unwrap();
    let result = assert_text(
        Command::new(TestRepo::bin_path())
            .args(["lint", "--", "--version"])
            .current_dir(dir.path())
            .env("GIT_STD_NO_UPDATE_CHECK", "1"),
    )
    .failure()
    .stdout_eq(snapbox::file!["../cmd/lint/text_after_dashes.stdout"])
    .stderr_eq(snapbox::file!["../cmd/lint/text_after_dashes.stderr"]);
    assert!(
        result.get_output().status.code().is_some(),
        "lint was interrupted"
    );
}

#[test]
fn lint_valid_message() {
    let dir = tempfile::tempdir().unwrap();
    assert_text(
        Command::new(TestRepo::bin_path())
            .args(["lint", "feat: add login"])
            .current_dir(dir.path()),
    )
    .success();
}
