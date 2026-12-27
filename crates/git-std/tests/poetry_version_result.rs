//! The version in `pyproject.toml` after `poetry version` ended without an error, and
//! the command that syncs `poetry.lock`.
//!
//! A program in place of poetry logs its arguments. `version` runs `$TOOL_VERSION`,
//! and `--version` prints `$POETRY_ANSWER`.
#![cfg(unix)]

mod version_file_support;

use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use version_file_support::{NO_USER_CONFIG, git, released, repository, text};

const PYPROJECT: &str = "[tool.poetry]\nname = \"a\"\nversion = \"1.0.0\"\n";
const MONOREPO: &str = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"a\"\n";
const CALVER: &str = "scheme = \"calver\"\n[versioning]\ncalver_format = \"YYYY.0M.PATCH\"\n";
/// An action that writes the version `$written`. The argument of the program is `$new`.
const WRITE: &str = "sed -i.bak \"s/1\\.0\\.0/$written/\" pyproject.toml; rm pyproject.toml.bak";
const SCRIPT: &str = "#!/bin/sh\necho \"poetry $*\" >> \"$TOOL_LOG\"\n\
    case \"$1\" in\n\
    --version) printf '%s' \"$POETRY_ANSWER\" ;;\n\
    version) new=$2; eval \"$TOOL_VERSION\" ;;\n\
    esac\nexit 0\n";

/// Run `git std` with a program that runs `action` for the command `version` and prints
/// `answer` for `--version`. Returns also a line `poetry <arguments>` for each call.
fn std_with(
    repo: &Path,
    args: &[&str],
    action: &str,
    answer: &str,
) -> (std::process::Output, String) {
    let path = std::env::var_os("PATH").unwrap();
    std_on_path(repo, args, action, answer, &path)
}

/// As [`std_with`], with `rest` as the directories of `PATH` after the one of the program.
fn std_on_path(
    repo: &Path,
    args: &[&str],
    action: &str,
    answer: &str,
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
        .env("TOOL_VERSION", action)
        .env("POETRY_ANSWER", answer)
        .envs(NO_USER_CONFIG)
        .env("GIT_STD_NO_UPDATE_CHECK", "1")
        .current_dir(repo)
        .output()
        .unwrap();
    let calls = std::fs::read_to_string(log).unwrap_or_default();
    (output, calls)
}

/// A project that uses Poetry, in `directory` of a repository with `config`.
fn project(config: &str, directory: &str) -> tempfile::TempDir {
    repository(&[
        (".git-std.toml", config),
        (&format!("{directory}pyproject.toml"), PYPROJECT),
        (&format!("{directory}poetry.lock"), ""),
    ])
}

/// The warning for `file`, in which poetry did not write `version`.
fn warning(file: &str, version: &str) -> String {
    format!(
        "warning: {file}: poetry version did not write {version} \u{2014} using built-in version update\n"
    )
}

/// Poetry 2.3 and later writes `1.1.0rc0` for `1.1.0-rc.0`, and `2027.1.0` for `2027.01.0`.
#[test]
fn the_release_has_the_exact_version_when_poetry_writes_another_form() {
    for (config, args, version, written) in [
        ("", ["bump", "--prerelease", "rc"], "1.1.0-rc.0", "1.1.0rc0"),
        (
            CALVER,
            ["bump", "--release-as", "2027.01.0"],
            "2027.01.0",
            "2027.1.0",
        ),
    ] {
        let repo = project(config, "");
        let action = format!("written={written}; {WRITE}");

        let (output, calls) = std_with(repo.path(), &args, &action, "");

        assert_eq!(output.status.code(), Some(0), "{output:?}");
        assert!(calls.starts_with(&format!("poetry version {version}\n")));
        let expected = PYPROJECT.replace("1.0.0", version);
        let tag = format!("v{version}:pyproject.toml");
        assert_eq!(git(repo.path(), &["show", &tag]), expected);
        let error = text(&output.stderr);
        assert!(
            error.contains(&warning("pyproject.toml", version)),
            "{error}"
        );
    }
}

#[test]
fn the_tag_command_accepts_the_release_commit() {
    let repo = project("", "");
    let action = format!("written=1.1.0rc0; {WRITE}");
    let args = ["bump", "--prerelease", "rc"];
    let (output, _) = std_with(repo.path(), &args, &action, "");
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    git(repo.path(), &["tag", "-d", "v1.1.0-rc.0"]);

    let (output, _) = std_with(repo.path(), &["tag", "HEAD"], "", "");

    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let tags = git(repo.path(), &["tag", "--points-at", "HEAD"]);
    assert_eq!(tags, "v1.1.0-rc.0\n");
}

#[test]
fn the_built_in_update_writes_the_version_when_poetry_writes_nothing() {
    let repo = project("", "");

    let (output, _) = std_with(repo.path(), &["bump"], "", "");

    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let expected = PYPROJECT.replace("1.0.0", "1.1.0");
    assert_eq!(released(repo.path(), "pyproject.toml"), expected);
    let error = text(&output.stderr);
    assert!(
        error.contains(&warning("pyproject.toml", "1.1.0")),
        "{error}"
    );
}

#[test]
fn the_warning_has_the_path_of_the_package() {
    let repo = project(MONOREPO, "a/");
    let action = format!("written=9.9.9; {WRITE}");

    let (output, _) = std_with(repo.path(), &["bump"], &action, "");

    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let expected = PYPROJECT.replace("1.0.0", "1.1.0");
    assert_eq!(released(repo.path(), "a/pyproject.toml"), expected);
    let error = text(&output.stderr);
    let message = warning("a/pyproject.toml", "1.1.0");
    assert!(error.contains(&message), "{error}");
}

#[test]
fn there_is_no_warning_when_poetry_writes_the_exact_version() {
    let repo = project("", "");
    let action = format!("written=$new; {WRITE}");

    let (output, _) = std_with(repo.path(), &["bump", "--prerelease", "rc"], &action, "");

    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let expected = PYPROJECT.replace("1.0.0", "1.1.0-rc.0");
    assert_eq!(released(repo.path(), "pyproject.toml"), expected);
    let error = text(&output.stderr);
    assert!(!error.contains("warning"), "{error}");
}

/// Poetry 2 has no option `--no-update`. Without it, Poetry 1 updates all dependencies.
#[test]
fn the_lock_command_depends_on_the_version_of_poetry() {
    for (answer, command) in [
        ("Poetry (version 2.5.3)\n", "poetry lock\n"),
        ("Poetry (version 1.8.5)\n", "poetry lock --no-update\n"),
        ("", "poetry lock --no-update\n"),
    ] {
        let repo = project("", "");
        let action = format!("written=$new; {WRITE}");

        let (output, calls) = std_with(repo.path(), &["bump"], &action, answer);

        assert_eq!(output.status.code(), Some(0), "{output:?}");
        let expected = format!("poetry version 1.1.0\npoetry --version\n{command}");
        assert_eq!(calls, expected, "{answer}");
        let error = text(&output.stderr);
        assert!(error.contains("Synced:"), "{error}");
        assert!(!error.contains("warning"), "{error}");
    }
}

#[test]
fn a_dry_run_does_not_run_poetry() {
    let repo = project("", "");

    let (output, calls) = std_with(repo.path(), &["bump", "--dry-run"], WRITE, "");

    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(calls, "");
}

/// Poetry can also manage only the dependencies of a project.
#[test]
fn there_is_no_warning_for_a_project_without_a_version() {
    for pyproject in [
        "[tool.poetry]\npackage-mode = false\n",
        "[project]\nname = \"a\"\ndynamic = [\"version\"]\n",
    ] {
        let repo = repository(&[("pyproject.toml", pyproject), ("poetry.lock", "")]);

        let (output, calls) = std_with(repo.path(), &["bump"], "", "");

        assert_eq!(output.status.code(), Some(0), "{output:?}");
        assert!(calls.starts_with("poetry version 1.1.0\n"), "{calls}");
        let error = text(&output.stderr);
        assert!(!error.contains("warning"), "{error}");
    }
}

/// The hint must not make Poetry 1 update all dependencies. The program deletes itself,
/// so the rest of `PATH` must not have the Poetry of the machine.
#[test]
fn the_hint_for_a_missing_poetry_keeps_the_dependencies() {
    let repo = project("", "");
    let action = format!("written=$new; {WRITE}; rm \"$0\"");
    let rest = std::ffi::OsStr::new("/usr/bin:/bin");

    let (output, calls) = std_on_path(repo.path(), &["bump"], &action, "", rest);

    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(calls, "poetry version 1.1.0\n");
    let error = text(&output.stderr);
    let hint = "poetry.lock not synced \u{2014} run 'poetry lock --no-update'\n";
    assert!(error.contains(hint), "{error}");
}

/// Poetry 2.3 and later writes the other form to both tables. The built-in update
/// writes only the version in `[project]`.
#[test]
fn only_the_project_table_gets_the_exact_version_when_both_tables_have_one() {
    let both = "[project]\nname = \"a\"\nversion = \"1.0.0\"\n\
        [tool.poetry]\nversion = \"1.0.0\"\n";
    let repo = repository(&[("pyproject.toml", both), ("poetry.lock", "")]);
    let action = "sed -i.bak \"s/1\\.0\\.0/1.1.0rc0/\" pyproject.toml; rm pyproject.toml.bak";

    let (output, _) = std_with(repo.path(), &["bump", "--prerelease", "rc"], action, "");

    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let expected = both
        .replacen("1.0.0", "1.1.0-rc.0", 1)
        .replace("1.0.0", "1.1.0rc0");
    assert_eq!(released(repo.path(), "pyproject.toml"), expected);
    let error = text(&output.stderr);
    assert!(
        error.contains(&warning("pyproject.toml", "1.1.0-rc.0")),
        "{error}"
    );
    let tag = std_with(repo.path(), &["tag", "HEAD", "--dry-run"], "", "").0;
    assert_eq!(tag.status.code(), Some(0), "{tag:?}");
}
