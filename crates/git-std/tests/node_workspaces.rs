//! The options of `npm version` that keep it from other files than its own `package.json`.
#![cfg(unix)]

mod node_tool_support;
mod version_file_support;

use std::path::Path;

use node_tool_support::{WRITE, std_with};
use version_file_support::{git, released, repository};

const PACKAGE_JSON: &str = "{\"name\": \"a\", \"version\": \"1.0.0\"}\n";
const PACKAGE_A: &str = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"a\"\n";

/// The options of a directory that is not a member of a workspace above it.
const ALONE: &str = "--no-include-workspace-root --no-workspaces";
/// The options of a member. With `--no-workspaces`, npm would not read the settings of
/// the root, such as `ignore-scripts`.
const MEMBER: &str = "--no-include-workspace-root";

/// The bump in `directory` starts npm one time, with `options`.
fn assert_options(directory: &Path, options: &str, case: &str) {
    let (output, calls) = std_with(directory, &["bump", "--yes"], WRITE);
    assert_eq!(output.status.code(), Some(0), "{case}: {output:?}");
    let expected = format!("npm version 1.1.0 --no-git-tag-version {options}\n");
    assert_eq!(calls, expected, "{case}");
}

/// As npm, the program writes the members if `workspaces` is set and the option is missing.
#[test]
fn a_workspaces_setting_does_not_change_the_members() {
    for (start, workspaces) in [
        ("", "[\"a\"]"),
        ("\u{feff}", "[\"a\"]"),
        ("", "{\"packages\": [\"a\"]}"),
        ("", "[\"a\"], \"x\": 1e999"),
    ] {
        let root = format!("{start}{{\"version\": \"1.0.0\", \"workspaces\": {workspaces}}}\n");
        let repo = repository(&[
            (".npmrc", "workspaces=true\n"),
            ("package.json", &root),
            ("a/package.json", PACKAGE_JSON),
        ]);
        let action =
            format!("case \"$arguments\" in *--no-workspaces*) ;; *) cd a;; esac; {WRITE}");

        let (output, _) = std_with(repo.path(), &["bump"], &action);

        assert_eq!(output.status.code(), Some(0), "{output:?}");
        let expected = root.replace("1.0.0", "1.1.0");
        assert_eq!(released(repo.path(), "package.json"), expected);
        assert_eq!(released(repo.path(), "a/package.json"), PACKAGE_JSON);
    }
}

#[test]
fn a_package_without_workspaces_gets_the_option_too() {
    let repo = repository(&[("package.json", PACKAGE_JSON)]);
    assert_options(repo.path(), ALONE, "root");
}

#[test]
fn only_a_package_below_a_workspace_reads_the_settings_of_the_root() {
    let nested = PACKAGE_JSON.replace("}", ", \"workspaces\": [\"b\"]}");
    for (root, package, options) in [
        ("{\"workspaces\": [\"a\"]}", PACKAGE_JSON, MEMBER),
        (
            "{\"workspaces\": {\"packages\": [\"a\"]}}",
            PACKAGE_JSON,
            MEMBER,
        ),
        ("\u{feff}{\"workspaces\": [\"a\"]}", PACKAGE_JSON, MEMBER),
        (
            "{\"workspaces\": [\"a\"], \"x\": 1e999}",
            PACKAGE_JSON,
            MEMBER,
        ),
        ("{\"workspaces\": [\"a\"]}", &nested, MEMBER),
        ("{}", PACKAGE_JSON, ALONE),
        ("{}", &nested, ALONE),
        ("[]", PACKAGE_JSON, ALONE),
    ] {
        let repo = repository(&[
            (".git-std.toml", PACKAGE_A),
            ("package.json", root),
            ("a/package.json", package),
        ]);
        assert_options(repo.path(), options, &format!("{root} {package}"));
        let expected = package.replace("1.0.0", "1.1.0");
        assert_eq!(released(repo.path(), "a/package.json"), expected);
    }
}

#[test]
fn a_workspace_two_directories_above_counts() {
    let config = PACKAGE_A.replace("path = \"a\"", "path = \"a/b/c\"");
    let repo = repository(&[
        (".git-std.toml", &config),
        ("package.json", "{\"workspaces\": [\"a/b/*\"]}"),
        ("a/b/c/package.json", PACKAGE_JSON),
    ]);
    std::fs::write(repo.path().join("a/b/c/change"), "new").unwrap();
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "--quiet", "-m", "feat: change"]);
    assert_options(repo.path(), MEMBER, "a/b/c");
}

/// The file is not in the release, so it does not have to be valid.
#[test]
fn a_file_above_that_cannot_be_read_does_not_count() {
    let repo = repository(&[
        (".git-std.toml", PACKAGE_A),
        (".gitignore", "/package.json\n"),
        ("package.json", "{\"workspaces\": [\"a\"],"),
        ("a/package.json", PACKAGE_JSON),
    ]);
    let (output, calls) = std_with(repo.path(), &["bump"], WRITE);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    // For the package, and for the root.
    let call = format!("npm version 1.1.0 --no-git-tag-version {ALONE}\n");
    assert_eq!(calls, call.repeat(2));
}

/// A workspace outside of the repository has no effect on the release.
#[test]
fn the_search_ends_at_the_root_of_the_work_tree() {
    let workspace = "{\"workspaces\": [\"*\"]}";
    let parent = tempfile::tempdir().unwrap();
    std::fs::write(parent.path().join("package.json"), workspace).unwrap();
    let repo = repository(&[("package.json", PACKAGE_JSON)]);
    let inside = parent.path().join("repo");
    std::fs::rename(repo.path(), &inside).unwrap();
    assert_options(&inside, ALONE, "repository in a workspace");

    let main = repository(&[
        (".gitignore", "/tree\n"),
        (
            "package.json",
            "{\"version\": \"1.0.0\", \"workspaces\": [\"*\"]}",
        ),
    ]);
    git(
        main.path(),
        &["worktree", "add", "--quiet", "-b", "other", "tree"],
    );
    assert_options(&main.path().join("tree"), ALONE, "work tree in a workspace");
}

#[test]
fn a_link_to_the_repository_changes_nothing() {
    let repo = repository(&[
        (".git-std.toml", PACKAGE_A),
        ("package.json", "{\"workspaces\": [\"a\"]}"),
        ("a/package.json", PACKAGE_JSON),
    ]);
    let parent = tempfile::tempdir().unwrap();
    let link = parent.path().join("link");
    std::os::unix::fs::symlink(repo.path(), &link).unwrap();
    assert_options(&link, MEMBER, "link");
}

/// With `workspaces=true`, npm refuses to update the lock file of a package without
/// `workspaces`. In a workspace, it works without the option.
#[test]
fn only_the_lock_file_of_a_package_without_a_workspace_gets_the_option() {
    let version = "\"version\": \"1.0.0\"";
    let plain = format!("{{{version}}}\n");
    let workspace = format!("{{{version}, \"workspaces\": [\"a\"]}}\n");
    for (root, lock, option) in [
        (&plain, "package-lock.json", " --no-workspaces"),
        (&plain, "a/package-lock.json", " --no-workspaces"),
        (&workspace, "package-lock.json", ""),
        (&workspace, "a/package-lock.json", ""),
    ] {
        let repo = repository(&[
            (".git-std.toml", PACKAGE_A),
            ("package.json", root),
            ("a/package.json", PACKAGE_JSON),
            (lock, "{}\n"),
        ]);

        let (output, calls) = std_with(repo.path(), &["bump"], WRITE);

        assert_eq!(output.status.code(), Some(0), "{output:?}");
        let installs: Vec<&str> = calls.lines().filter(|c| c.contains("install")).collect();
        let expected = format!("npm install --package-lock-only --save{option}");
        assert_eq!(installs, [expected], "{root} {lock}");
    }
}
