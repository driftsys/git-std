//! A program in place of poetry, for the tests of `git std bump` in a Poetry project.
//!
//! The program logs its arguments. `version` runs `$TOOL_VERSION`. `--version` runs
//! `$POETRY_ASK`, or prints `$POETRY_ANSWER` if there is no such action.
#![allow(dead_code)] // Each test file uses only a part.

use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use super::version_file_support::{NO_USER_CONFIG, repository};

pub const PYPROJECT: &str = "[tool.poetry]\nname = \"a\"\nversion = \"1.0.0\"\n";
pub const MONOREPO: &str = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"a\"\n";
pub const CALVER: &str = "scheme = \"calver\"\n[versioning]\ncalver_format = \"YYYY.0M.PATCH\"\n";
/// An action that writes the version `$written`. The argument of the program is `$new`.
pub const WRITE: &str =
    "sed -i.bak \"s/1\\.0\\.0/$written/\" pyproject.toml; rm pyproject.toml.bak";
const SCRIPT: &str = "#!/bin/sh\necho \"poetry $*\" >> \"$TOOL_LOG\"\n\
    case \"$1\" in\n\
    --version) if [ -n \"$POETRY_ASK\" ]; then eval \"$POETRY_ASK\"; \
    else printf '%s' \"$POETRY_ANSWER\"; fi ;;\n\
    version) new=$2; eval \"$TOOL_VERSION\" ;;\n\
    esac\nexit 0\n";

/// Run `git std` with a program that runs `action` for the command `version` and prints
/// `answer` for `--version`. Returns also a line `poetry <arguments>` for each call.
pub fn std_with(
    repo: &Path,
    args: &[&str],
    action: &str,
    answer: &str,
) -> (std::process::Output, String) {
    let path = std::env::var_os("PATH").unwrap();
    std_on_path(repo, args, action, answer, &path)
}

/// As [`std_with`], with `rest` as the directories of `PATH` after the one of the program.
pub fn std_on_path(
    repo: &Path,
    args: &[&str],
    action: &str,
    answer: &str,
    rest: &std::ffi::OsStr,
) -> (std::process::Output, String) {
    let variables = [("TOOL_VERSION", action), ("POETRY_ANSWER", answer)];
    std_in(repo, args, &variables, rest)
}

/// Run `git std` with the program and `variables` in its environment, and with `rest` as
/// the directories of `PATH` after the one of the program.
pub fn std_in(
    repo: &Path,
    args: &[&str],
    variables: &[(&str, &str)],
    rest: &std::ffi::OsStr,
) -> (std::process::Output, String) {
    let tools = tempfile::tempdir().unwrap();
    let log = tools.path().join("log");
    let file = tools.path().join("poetry");
    std::fs::write(&file, SCRIPT).unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
    let paths = std::iter::once(tools.path().to_path_buf()).chain(std::env::split_paths(rest));
    let output = assert_cmd::Command::cargo_bin("git-std")
        .unwrap()
        .args(args)
        .env("PATH", std::env::join_paths(paths).unwrap())
        .env("TOOL_LOG", &log)
        .env_remove("NO_COLOR")
        .envs(variables.iter().copied())
        .envs(NO_USER_CONFIG)
        .env("GIT_STD_NO_UPDATE_CHECK", "1")
        .current_dir(repo)
        .output()
        .unwrap();
    let calls = std::fs::read_to_string(log).unwrap_or_default();
    (output, calls)
}

/// A project that uses Poetry, in `directory` of a repository with `config`.
pub fn project(config: &str, directory: &str) -> tempfile::TempDir {
    repository(&[
        (".git-std.toml", config),
        (&format!("{directory}pyproject.toml"), PYPROJECT),
        (&format!("{directory}poetry.lock"), ""),
    ])
}

/// The warning for `file`, in which poetry did not write `version`.
pub fn warning(file: &str, version: &str) -> String {
    format!(
        "warning: {file}: poetry version did not write {version} \u{2014} using built-in version update\n"
    )
}
