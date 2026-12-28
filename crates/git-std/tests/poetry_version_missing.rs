//! A Poetry project without a version, or whose version `poetry version` removes, and the
//! question `poetry --version`.
//!
//! A program in place of poetry logs its arguments: see `poetry_support`.
#![cfg(unix)]

mod poetry_support;
mod version_file_support;

use poetry_support::{MONOREPO, project, std_in, std_with, warning};
use version_file_support::{git, released, repository, text};

/// An action that removes the version.
const REMOVE: &str = "grep -v '^version' pyproject.toml > t; mv t pyproject.toml";

#[test]
fn the_bump_stops_when_poetry_removes_the_version() {
    for (config, directory) in [("", ""), (MONOREPO, "a/")] {
        let repo = project(config, directory);
        let file = format!("{directory}pyproject.toml");

        let (output, _) = std_with(repo.path(), &["bump"], REMOVE, "");

        assert_eq!(output.status.code(), Some(2), "{file}: {output:?}");
        let error = text(&output.stderr);
        assert!(error.contains(&warning(&file, "1.1.0")), "{error}");
        let cause = "it has no version that the built-in update can replace";
        let message = format!("error: cannot write {file}: {cause}\n");
        assert!(error.contains(&message), "{error}");
        assert!(!git(repo.path(), &["tag"]).contains("1.1.0"), "{file}");
        let subject = git(repo.path(), &["log", "-1", "--format=%s"]);
        assert_eq!(subject, "feat: change\n", "{file}");
    }
}

/// Poetry can also manage only the dependencies of a project. Poetry 1 adds a version to
/// such a file, so the bump does not run `poetry version`.
#[test]
fn a_project_without_a_version_is_not_written_and_its_lock_file_is_synced() {
    for pyproject in [
        "[tool.poetry]\npackage-mode = false\n",
        "[project]\nname = \"a\"\ndynamic = [\"version\"]\n",
    ] {
        let repo = repository(&[("pyproject.toml", pyproject), ("poetry.lock", "")]);
        let action = "echo \"version = \\\"$new\\\"\" >> pyproject.toml";

        let (planned, calls) = std_with(repo.path(), &["bump", "--dry-run"], action, "");
        assert_eq!(planned.status.code(), Some(0), "{planned:?}");
        assert_eq!(calls, "");
        let planned = text(&planned.stderr);
        assert!(planned.contains("Would sync:"), "{planned}");
        assert!(planned.contains("poetry.lock"), "{planned}");

        let (output, calls) = std_with(repo.path(), &["bump"], action, "");

        assert_eq!(output.status.code(), Some(0), "{output:?}");
        let expected = "poetry --version --no-ansi\npoetry lock --no-update\n";
        assert_eq!(calls, expected);
        let error = text(&output.stderr);
        assert!(error.contains("Synced:"), "{error}");
        assert!(!error.contains("warning"), "{error}");
        assert_eq!(released(repo.path(), "pyproject.toml"), pyproject);
    }
}

/// The question runs in the directory of the project, without colour, and its error
/// output is not shown.
#[test]
fn the_question_for_the_version_of_poetry_runs_in_the_project_without_colour() {
    let ask = "echo 'poetry noise' >&2; \
        [ -f pyproject.toml ] && [ \"$2\" = --no-ansi ] && [ \"$NO_COLOR\" = 1 ] \
        && echo 'Poetry (version 2.5.3)'";
    let repo = project(MONOREPO, "a/");
    let variables = [("TOOL_VERSION", "true"), ("POETRY_ASK", ask)];
    let path = std::env::var_os("PATH").unwrap();

    let (output, calls) = std_in(repo.path(), &["bump"], &variables, &path);

    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let expected = "poetry version 1.1.0\npoetry --version --no-ansi\npoetry lock\n";
    assert_eq!(calls, expected);
    assert!(!text(&output.stderr).contains("poetry noise"), "{output:?}");
}

/// Such a poetry is not known to be Poetry 2, so the dependencies must not be updated.
#[test]
fn a_poetry_that_refuses_the_question_gets_the_lock_command_of_poetry_1() {
    let ask = "echo 'The option \"--no-ansi\" does not exist' >&2; exit 1";
    let repo = project("", "");
    let variables = [("TOOL_VERSION", "true"), ("POETRY_ASK", ask)];
    let path = std::env::var_os("PATH").unwrap();

    let (output, calls) = std_in(repo.path(), &["bump"], &variables, &path);

    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let expected = "poetry version 1.1.0\npoetry --version --no-ansi\npoetry lock --no-update\n";
    assert_eq!(calls, expected);
}

/// Poetry writes the other form to both tables. The built-in update corrects `[project]`,
/// and an entry of `version_files` corrects `[tool.poetry]`.
#[test]
fn a_file_that_poetry_and_an_entry_write_is_named_once() {
    let both = "[project]\nname = \"a\"\nversion = \"1.0.0\"\n\
        [tool.poetry]\nversion = \"1.0.0\"\n";
    let config = "[[version_files]]\npath = \"pyproject.toml\"\n\
        regex = '\\[tool\\.poetry\\]\\nversion = \"([^\"]+)\"'\n";
    let repo = repository(&[
        (".git-std.toml", config),
        ("pyproject.toml", both),
        ("poetry.lock", ""),
    ]);
    let action = "sed -i.bak \"s/1\\.0\\.0/1.1.0rc0/\" pyproject.toml; rm pyproject.toml.bak";
    let args = ["bump", "--prerelease", "rc", "--format", "json"];

    let (output, _) = std_with(repo.path(), &args, action, "");

    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let result: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let expected = serde_json::json!([{
        "path": "pyproject.toml",
        "old_version": "1.0.0",
        "new_version": "1.1.0-rc.0",
    }]);
    assert_eq!(result["updated_files"], expected, "{result}");
    let released = released(repo.path(), "pyproject.toml");
    assert_eq!(released, both.replace("1.0.0", "1.1.0-rc.0"));
}
