//! `git std tag` reads a link in the release tree as the bump does.
#![cfg(unix)]

mod release_support;
mod tag_support;
use release_support::*;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;
use tag_support::*;

const SUBJECT: &str = "chore(release): 1.1.0";

fn link(root: &Path, target: &str, name: &str) {
    let path = root.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let _ = std::fs::remove_file(&path);
    symlink(target, path).unwrap();
}

/// A release made by hand with `files` and `links` of (name, target).
fn linked(config: &str, files: &[(&str, &str)], links: &[(&str, &str)]) -> tempfile::TempDir {
    let r = release(config, files, "chore: add files");
    for (name, target) in links {
        link(r.path(), target, name);
    }
    git(r.path(), &["add", "."]);
    git(r.path(), &["commit", "--allow-empty", "-m", SUBJECT]);
    r
}

#[test]
fn a_link_through_linked_directories_cannot_hide_an_old_version() {
    let old = [("stored/VERSION", "1.0.0\n"), ("stored/sub/x", "")];
    for links in [
        &[("VERSION", "current/VERSION"), ("current", "stored")][..],
        // `..` after a linked directory is the parent of its target.
        &[("VERSION", "current/../VERSION"), ("current", "stored/sub")],
        &[("VERSION", "./stored/VERSION")],
        &[("VERSION", "a"), ("a", "b"), ("b", "stored/VERSION")],
        &[
            ("VERSION", "a"),
            ("a", "b"),
            ("b", "c"),
            ("c", "d"),
            ("d", "e"),
            ("e", "f"),
            ("f", "g"),
            ("g", "h"),
            ("h", "i"),
            ("i", "stored/VERSION"),
        ],
    ] {
        let r = linked("", &old, links);

        let error = refusal(r.path());

        assert!(error.contains("version mismatch"), "{links:?}: {error}");
    }
}

#[test]
fn a_manifest_behind_a_linked_directory_names_its_members() {
    let files = [
        ("stored/Cargo.toml", "[workspace]\nmembers=['m']\n"),
        ("m/Cargo.toml", "[package]\nname='m'\nversion='1.0.0'\n"),
    ];
    let links = [("Cargo.toml", "current/Cargo.toml"), ("current", "stored")];
    let r = linked("", &files, &links);

    let error = refusal(r.path());

    assert!(error.contains("mismatch in m/Cargo.toml"), "{error}");
}

#[test]
fn a_link_in_a_package_cannot_hide_an_old_version() {
    let config = "monorepo=true\n[[packages]]\nname='a'\npath='one'\n";
    for target in ["../stored/old", "./../stored/old"] {
        let r = release(config, &[("stored/old", "1.0.0\n")], "chore: add files");
        link(r.path(), target, "one/VERSION");
        commit_all(r.path(), "chore(release): a@1.1.0");

        let error = refusal(r.path());

        assert!(error.contains("mismatch in one/VERSION"), "{error}");
    }
}

#[test]
fn an_executable_version_file_is_checked() {
    let r = release("", &[], "chore: initial");
    write(r.path(), "VERSION", "1.0.0\n");
    let mode = std::fs::Permissions::from_mode(0o755);
    std::fs::set_permissions(r.path().join("VERSION"), mode).unwrap();
    commit_all(r.path(), SUBJECT);

    assert!(refusal(r.path()).contains("version mismatch in VERSION"));
}

/// The bump releases with a circle of links, which has no file.
#[test]
fn a_circle_of_links_and_a_submodule_are_skipped() {
    let r = linked("", &[], &[("docs/VERSION", "b"), ("docs/b", "VERSION")]);
    assert_accepted(r.path());

    commit_entry(r.path(), "160000", b"", "lib/VERSION", SUBJECT);
    assert_accepted(r.path());
}

#[test]
fn a_link_target_that_is_not_utf8_is_skipped() {
    let r = release("", &[], "chore: initial");
    commit_entry(r.path(), "120000", b"caf\xe9", "docs/VERSION", SUBJECT);

    assert_accepted(r.path());
}

const ENTRY: &str = "version_files=[{path='*.md', regex='Version: (.*)'}]\n";

/// The pattern finds no version in the target, so a bump only warns.
#[test]
fn a_link_that_an_entry_covers_without_a_match_is_accepted() {
    let literal = "version_files=[{path='app.txt', regex='app (.*)'}]\n";
    for (config, name) in [
        (ENTRY, "tools/agent/CLAUDE.md"),
        (ENTRY, "CLAUDE.md"),
        (literal, "app.txt"),
    ] {
        let r = project(config, &[("notes", "nothing\n")]);
        let target = "../".repeat(name.matches('/').count()) + "notes";
        link(r.path(), &target, name);
        commit_all(r.path(), "chore: add a link");

        assert_bump_is_accepted(r.path(), &[]);
    }
}

#[test]
fn a_dangling_link_or_a_linked_directory_without_the_file_is_accepted() {
    for (path, name, target) in [
        ("app.txt", "app.txt", "gone"),
        ("linked/app.txt", "linked", "stored"),
    ] {
        let config = format!("version_files=[{{path='{path}', regex='app (.*)'}}]\n");
        let r = project(&config, &[("stored/other", "")]);
        link(r.path(), target, name);
        commit_all(r.path(), "chore: add a link");

        assert_bump_is_accepted(r.path(), &[]);
    }
}

/// A submodule or a link to a directory is no file, and the bump ignores it.
#[test]
fn a_glob_skips_submodules_and_linked_directories() {
    let config = "version_files=[{path='apps/*', regex='app (.*)'}]\n";
    let r = project(config, &[("apps/a", "app 1.0.0\n"), ("v2/x", "")]);
    link(r.path(), "../v2", "apps/latest");
    commit_all(r.path(), "chore: add a link");
    bump(r.path(), &[]);
    assert_accepted(r.path());

    git(r.path(), &["tag", "--delete", "v1.1.0"]);
    commit_entry(r.path(), "160000", b"", "apps/lib", SUBJECT);
    assert_accepted(r.path());
}

/// A bump follows the link to a directory and stops.
#[test]
fn a_glob_through_a_linked_directory_is_refused_if_it_finds_a_version() {
    let config = "version_files=[{path='packages/*/app.txt', regex='app (.*)'}]\n";
    let r = linked(
        config,
        &[("web-src/app.txt", "app 1.0.0\n")],
        &[("packages/web", "../web-src")],
    );

    let error = refusal(r.path());

    assert!(
        error.contains("not a regular file: packages/web/app.txt"),
        "{error}"
    );
}

#[test]
fn a_recursive_glob_does_not_go_through_a_linked_directory() {
    let config = "version_files=[{path='docs/**/app.txt', regex='app (.*)'}]\n";
    let repo = project(config, &[("docs/v2/app.txt", "app 1.0.0\n")]);
    link(repo.path(), "v2", "docs/latest");
    commit_all(repo.path(), "chore: add a link");
    assert_bump_is_accepted(repo.path(), &[]);
    assert_eq!(
        git(repo.path(), &["show", "HEAD:docs/v2/app.txt"]),
        "app 1.1.0"
    );
}

#[test]
fn a_name_after_a_recursive_one_goes_through_a_linked_directory() {
    for pattern in ["packages/**/web/app.txt", "**/w*/app.txt"] {
        let config = format!("version_files=[{{path='{pattern}', regex='app (.*)'}}]\n");
        let repo = linked(
            &config,
            &[("web-src/app.txt", "app 1.0.0\n")],
            &[("packages/web", "../web-src")],
        );
        let error = refusal(repo.path());
        assert!(
            error.contains("not a regular file: packages/web/app.txt"),
            "{pattern}: {error}"
        );
    }
}

#[test]
fn a_wildcard_follows_a_link_before_a_subdirectory() {
    let config = "version_files=[{path='packages/*/sub/v.txt', regex='app (.*)'}]\n";
    let repo = linked(
        config,
        &[
            ("packages/a/sub/v.txt", "app 1.1.0\n"),
            ("web-src/sub/v.txt", "app 1.0.0\n"),
        ],
        &[("packages/web", "../web-src")],
    );

    let error = refusal(repo.path());
    assert!(
        error.contains("not a regular file: packages/web/sub/v.txt"),
        "{error}"
    );
}

#[test]
fn a_recursive_glob_can_match_only_behind_a_link() {
    let config = "version_files=[{path='docs/**/v.txt', regex='app (.*)'}]\n";
    let repo = project(config, &[("store/v.txt", "app 1.0.0\n")]);
    link(repo.path(), "../store", "docs/latest");
    commit_all(repo.path(), "chore: add a link");

    assert_bump_is_accepted(repo.path(), &[]);
}

#[test]
fn a_recursive_glob_can_match_only_below_node_modules() {
    let config = "version_files=[{path='packages/**/v.txt', regex='app (.*)'}]\n";
    let file = "packages/a/node_modules/dep/v.txt";
    let repo = project(config, &[(file, "app 1.0.0\n")]);

    assert_bump_is_accepted(repo.path(), &[]);
    assert_eq!(
        git(repo.path(), &["show", &format!("HEAD:{file}")]),
        "app 1.0.0"
    );
}

#[test]
fn only_the_entry_that_follows_the_link_checks_its_version() {
    let config = "version_files=[{path='docs/*/*.txt', regex='none (.*)'}, \
                  {path='docs/**/*.txt', regex='app (.*)'}]\n";
    let repo = project(config, &[("docs/v2/v.txt", "app 1.0.0\n")]);
    link(repo.path(), "v2", "docs/latest");
    commit_all(repo.path(), "chore: add a link");

    assert_bump_is_accepted(repo.path(), &[]);
}

#[test]
fn an_entry_that_follows_the_link_and_finds_a_version_refuses_the_release() {
    let config = "version_files=[{path='docs/*/*.txt', regex='app (.*)'}, \
                  {path='docs/**/*.txt', regex='app (.*)'}]\n";
    let repo = linked(
        config,
        &[("docs/v2/v.txt", "app 1.0.0\n")],
        &[("docs/latest", "v2")],
    );

    let error = refusal(repo.path());
    assert!(
        error.contains("not a regular file: docs/latest/v.txt"),
        "{error}"
    );
}
