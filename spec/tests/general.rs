#[path = "../support/text.rs"]
mod text;

use snapbox::cmd::Command;
use text::assert_text;

#[test]
fn general_completions_help() {
    assert_text(Command::cargo_bin("git-std").args(["--completions", "bash"])).success();
}

#[test]
fn general_help() {
    assert_text(Command::cargo_bin("git-std").args(["--help"]))
        .success()
        .stdout_eq(snapbox::file!["cmd/general/help.stdout"]);
}

#[test]
fn general_tag_help() {
    assert_text(Command::cargo_bin("git-std").args(["tag", "--help"]))
        .success()
        .stdout_eq(snapbox::file!["cmd/general/tag_help.stdout"]);
}

#[test]
fn general_unknown_command() {
    assert_text(Command::cargo_bin("git-std").args(["does-not-exist"]))
        .code(2)
        .stderr_eq(snapbox::file!["cmd/general/unknown_command.stderr"]);
}

#[test]
fn general_version() {
    assert_text(Command::cargo_bin("git-std").args(["--version"]))
        .success()
        .stdout_eq(snapbox::file!["cmd/general/version.stdout"]);
}

#[test]
fn general_version_after_command() {
    assert_text(Command::cargo_bin("git-std").args(["lint", "--version"]))
        .code(2)
        .stdout_eq(snapbox::file!["cmd/general/version_after_command.stdout"])
        .stderr_eq(snapbox::file!["cmd/general/version_after_command.stderr"]);
}
