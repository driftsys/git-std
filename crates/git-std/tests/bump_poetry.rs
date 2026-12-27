//! `git std bump` in a Poetry project, with a `poetry` command that fails unless
//! a test replaces it.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Output};

const POETRY: &str = "[tool.poetry]\nname = \"a\"\nversion = \"1.0.0\"\n";

fn command(program: impl AsRef<std::ffi::OsStr>, repo: &Path, args: &[&str]) -> Output {
    let path = format!("{}:/usr/bin:/bin", repo.join(".git/tools").display());
    Command::new(program)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("PATH", path)
        .env_remove("GIT_STD_SKIP_HOOKS")
        .current_dir(repo)
        .output()
        .unwrap()
}

fn git(repo: &Path, args: &[&str]) -> String {
    let output = command("git", repo, args);
    assert!(output.status.success(), "git {args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap()
}

fn bump(repo: &Path, args: &[&str]) -> Output {
    let program = assert_cmd::cargo::cargo_bin("git-std");
    command(program, repo, &[&["bump"], args].concat())
}

/// A repository at 1.0.0 with a `feat` commit after the tags.
fn fixture(config: &str, directory: &str, pyproject: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path();
    git(repo, &["init", "--quiet", "--initial-branch=main"]);
    git(repo, &["config", "user.name", "Test"]);
    git(repo, &["config", "user.email", "test@test.com"]);
    let project = repo.join(directory);
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(repo.join(".git-std.toml"), config).unwrap();
    std::fs::write(project.join("pyproject.toml"), pyproject).unwrap();
    std::fs::write(project.join("poetry.lock"), "").unwrap();
    let tools = repo.join(".git/tools");
    std::fs::create_dir(&tools).unwrap();
    std::fs::write(tools.join("poetry"), "#!/bin/sh\nexit 1\n").unwrap();
    std::fs::set_permissions(tools.join("poetry"), PermissionsExt::from_mode(0o755)).unwrap();
    git(repo, &["add", "."]);
    git(repo, &["commit", "--quiet", "-m", "chore: initialize"]);
    git(repo, &["tag", "v1.0.0"]);
    git(repo, &["tag", "a@1.0.0"]);
    std::fs::write(project.join("change"), "new\n").unwrap();
    git(repo, &["add", "."]);
    git(repo, &["commit", "--quiet", "-m", "feat: add"]);
    dir
}

#[test]
fn the_version_in_the_poetry_table_is_updated() {
    let monorepo = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"a\"\n";
    for (config, directory, tag) in [("", "", "v1.1.0"), (monorepo, "a/", "a@1.1.0")] {
        let repo = fixture(config, directory, POETRY);

        let output = bump(repo.path(), &[]);

        assert_eq!(output.status.code(), Some(0), "{output:?}");
        let file = format!("{tag}:{directory}pyproject.toml");
        let expected = POETRY.replace("1.0.0", "1.1.0");
        assert_eq!(git(repo.path(), &["show", &file]), expected);
    }
}

#[test]
fn a_dry_run_lists_the_file() {
    let repo = fixture("", "", POETRY);

    let output = bump(repo.path(), &["--dry-run"]);

    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let text = String::from_utf8(output.stderr).unwrap();
    let line = text.lines().find(|line| line.contains("pyproject.toml"));
    let line = line.unwrap_or_else(|| panic!("{text}"));
    assert!(line.contains("1.0.0 \u{2192} 1.1.0"), "{text}");
}

const NOTATION: &str = "the built-in update needs a version that is a string";
const INVALID: &str = "it is not a valid TOML file";

fn assert_stopped(repo: &Path, cause: &str) {
    assert_stopped_with(repo, &format!("cannot write pyproject.toml: {cause}"));
}

fn assert_stopped_with(repo: &Path, message: &str) {
    let head = git(repo, &["rev-parse", "HEAD"]);
    let output = bump(repo, &[]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let text = String::from_utf8(output.stderr).unwrap();
    assert!(text.contains(message), "{text}");
    assert_eq!(git(repo, &["rev-parse", "HEAD"]), head);
    assert_eq!(git(repo, &["tag"]), "a@1.0.0\nv1.0.0\n");
}

#[test]
fn each_toml_form_of_the_version_is_updated() {
    for pyproject in [
        "tool.poetry.version = \"1.0.0\"\n",
        "project = { name = \"a\", version = \"1.0.0\" }\n",
        "project.version = \"1.0.0\"\n[tool.poetry]\nversion = \"0.9.0\"\n",
        "[project] # name\nversion = \"1.0.0\"\n[tool.poetry]\nversion = \"0.9.0\"\n",
    ] {
        let repo = fixture("", "", pyproject);

        let output = bump(repo.path(), &[]);

        assert_eq!(output.status.code(), Some(0), "{output:?}");
        let written = git(repo.path(), &["show", "v1.1.0:pyproject.toml"]);
        assert_eq!(written, pyproject.replace("1.0.0", "1.1.0"));
    }
}

/// The built-in update must not write another version than the one in `project`.
#[test]
fn a_version_that_cannot_be_updated_stops_the_bump() {
    for (pyproject, cause) in [
        ("[tool.poetry]\nversion = 1\n", NOTATION),
        (
            "[project]\nversion = 1\n[tool.poetry]\nversion = \"1.0.0\"\n",
            NOTATION,
        ),
        ("tool.poetry.version = \"1.0.0\"\nbroken =\n", INVALID),
    ] {
        let repo = fixture("", "", pyproject);
        assert_stopped(repo.path(), cause);
    }
}

#[test]
fn another_updated_file_does_not_prevent_the_stop() {
    let repo = fixture("", "", "tool.poetry.version = 1\n");
    let package = "{\n  \"version\": \"1.0.0\"\n}\n";
    std::fs::write(repo.path().join("package.json"), package).unwrap();
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "--quiet", "-m", "feat: package"]);

    assert_stopped(repo.path(), NOTATION);
}

#[test]
fn a_project_without_poetry_does_not_stop_the_bump() {
    let repo = fixture("", "", "[project]\nversion = 1\n");
    git(repo.path(), &["rm", "--quiet", "poetry.lock"]);
    git(repo.path(), &["commit", "--quiet", "-m", "feat: remove"]);

    let output = bump(repo.path(), &[]);

    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let tags = git(repo.path(), &["tag", "--points-at", "HEAD"]);
    assert_eq!(tags, "v1.1.0\n");
}

/// Poetry can also manage only the dependencies of a project.
#[test]
fn a_project_without_a_version_does_not_stop_the_bump() {
    let repo = fixture("", "", "[tool.poetry]\npackage-mode = false\n");

    let output = bump(repo.path(), &[]);

    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(
        git(repo.path(), &["tag", "--points-at", "HEAD"]),
        "v1.1.0\n"
    );
}

#[test]
fn a_file_that_cannot_be_read_stops_the_bump() {
    let repo = fixture("", "", POETRY);
    let latin1 = b"[tool.poetry]\nname = \"\xe9\"\nversion = \"1.0.0\"\n";
    std::fs::write(repo.path().join("pyproject.toml"), latin1).unwrap();
    git(
        repo.path(),
        &["commit", "--all", "--quiet", "-m", "feat: name"],
    );

    let cause = "stream did not contain valid UTF-8";
    assert_stopped_with(repo.path(), &format!("cannot read pyproject.toml: {cause}"));
}

#[test]
fn the_version_is_updated_without_a_poetry_command() {
    let repo = fixture("", "", POETRY);
    std::fs::remove_file(repo.path().join(".git/tools/poetry")).unwrap();

    let output = bump(repo.path(), &[]);

    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let expected = POETRY.replace("1.0.0", "1.1.0");
    let written = git(repo.path(), &["show", "v1.1.0:pyproject.toml"]);
    assert_eq!(written, expected);
}

#[test]
fn a_working_poetry_command_writes_the_version() {
    let repo = fixture("", "", "tool.poetry.version = \"1.0.0\"\n");
    let script = "#!/bin/sh\n[ \"$1\" = version ] || exit 0\n\
        echo \"tool.poetry.version = \\\"$2\\\" # poetry\" > pyproject.toml\n";
    std::fs::write(repo.path().join(".git/tools/poetry"), script).unwrap();

    let output = bump(repo.path(), &[]);

    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let written = git(repo.path(), &["show", "v1.1.0:pyproject.toml"]);
    assert_eq!(written, "tool.poetry.version = \"1.1.0\" # poetry\n");
}

/// `uv.lock` has priority over `poetry.lock`.
#[test]
fn the_poetry_command_is_not_used_with_a_uv_lock_file() {
    let repo = fixture("", "", POETRY);
    let script = "#!/bin/sh\necho \"# poetry\" > pyproject.toml\n";
    std::fs::write(repo.path().join(".git/tools/poetry"), script).unwrap();
    std::fs::write(repo.path().join("uv.lock"), "").unwrap();
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "--quiet", "-m", "feat: uv"]);

    let output = bump(repo.path(), &[]);

    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let written = git(repo.path(), &["show", "v1.1.0:pyproject.toml"]);
    assert_eq!(written, POETRY.replace("1.0.0", "1.1.0"));
}

/// The configuration can handle a notation that the built-in update does not.
#[test]
fn a_custom_version_file_can_write_what_the_built_in_update_cannot() {
    let config = "[[version_files]]\npath = \"pyproject.toml\"\nregex = 'version = \"([^\"]+)\"'\n";
    let pyproject = "[project]\nversion = 1.0\n[other]\nversion = \"1.0.0\"\n";
    let repo = fixture(config, "", pyproject);

    let output = bump(repo.path(), &[]);

    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let written = git(repo.path(), &["show", "v1.1.0:pyproject.toml"]);
    assert_eq!(written, pyproject.replace("1.0.0", "1.1.0"));
}

/// The table shows that the project uses Poetry.
#[test]
fn a_poetry_project_without_a_lock_file_stops_the_bump_too() {
    let repo = fixture("", "", "tool.poetry.version = 1\n");
    git(repo.path(), &["rm", "--quiet", "poetry.lock"]);
    git(
        repo.path(),
        &["commit", "--quiet", "-m", "feat: remove the lock file"],
    );

    assert_stopped(repo.path(), NOTATION);
}
