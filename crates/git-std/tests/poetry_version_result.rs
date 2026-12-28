//! The version in `pyproject.toml` after `poetry version` ended without an error, and
//! the command that syncs `poetry.lock`.
//!
//! A program in place of poetry logs its arguments: see `poetry_support`.
#![cfg(unix)]

mod poetry_support;
mod version_file_support;

use poetry_support::{CALVER, MONOREPO, PYPROJECT, WRITE, project, std_on_path, std_with, warning};
use version_file_support::{git, released, repository, text};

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
        ("Poetry (version 10.0.0)\n", "poetry lock\n"),
        ("Poetry (version 1.8.5)\n", "poetry lock --no-update\n"),
        ("", "poetry lock --no-update\n"),
    ] {
        let repo = project("", "");
        let action = format!("written=$new; {WRITE}");

        let (output, calls) = std_with(repo.path(), &["bump"], &action, answer);

        assert_eq!(output.status.code(), Some(0), "{output:?}");
        let expected = format!("poetry version 1.1.0\npoetry --version --no-ansi\n{command}");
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

/// The hint must not make Poetry 1 update all dependencies. The program deletes itself,
/// so the rest of `PATH` must not have the Poetry of the machine: it has only the
/// directory of the programs of Git. `sed` and `rm` are called with their paths.
#[test]
fn the_hint_for_a_missing_poetry_keeps_the_dependencies() {
    let repo = project("", "");
    let action = "/usr/bin/sed -i.bak \"s/1\\.0\\.0/$new/\" pyproject.toml; \
        /bin/rm pyproject.toml.bak \"$0\"";
    let rest = git(repo.path(), &["--exec-path"]);
    let rest = std::ffi::OsStr::new(rest.trim_end());

    let (output, calls) = std_on_path(repo.path(), &["bump"], action, "", rest);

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
