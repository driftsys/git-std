//! `git std tag` on a release commit with symbolic links.
#![cfg(unix)]

mod release_support;
mod tag_support;
use release_support::*;
use std::path::Path;
use tag_support::*;

fn link(root: &Path, target: &str, name: &str) {
    let path = root.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let _ = std::fs::remove_file(&path);
    std::os::unix::fs::symlink(target, path).unwrap();
}

#[test]
fn links_with_the_name_of_a_version_file_are_accepted() {
    for (target, name) in [
        ("../VERSION", "m/VERSION"),
        ("../notes", "docs/VERSION"),
        ("../missing", "m/VERSION"),
    ] {
        let r = project("", &[("notes", "1.0.0\n")]);
        link(r.path(), target, name);
        commit_all(r.path(), "chore: add a link");

        assert_bump_is_accepted(r.path(), &[]);
    }
}

/// A bump stops at such a link, so it did not make this release.
#[test]
fn a_link_to_a_file_with_another_version_is_still_refused() {
    for (name, content) in [
        ("VERSION", "1.0.0\n"),
        ("package.json", r#"{"version": "1.0.0"}"#),
    ] {
        let r = project("", &[("stored/old", content)]);
        link(r.path(), "stored/old", name);
        if name != "VERSION" {
            write(r.path(), "VERSION", "1.1.0\n");
        }
        commit_all(r.path(), "chore(release): 1.1.0");

        let output = tag(r.path(), &["HEAD", "--dry-run"]);

        assert_eq!(output.status.code(), Some(1), "{name}: {output:?}");
        let error = String::from_utf8(output.stderr).unwrap();
        let expected = format!("version mismatch in {name}");
        assert!(error.contains(&expected), "{error}");
    }
}

#[test]
fn a_linked_configuration_or_configured_source_is_still_refused() {
    let entry = "version_files=[{path='app.txt', regex='app (.*)'}]\n";
    for name in ["app.txt", ".git-std.toml"] {
        let r = project(entry, &[("app.txt", "app 1.0.0\n"), ("stored", entry)]);
        link(r.path(), "stored", name);
        commit_all(r.path(), "chore(release): 1.0.0");

        let output = tag(r.path(), &["HEAD", "--dry-run"]);

        assert_eq!(output.status.code(), Some(1), "{name}: {output:?}");
        let error = String::from_utf8(output.stderr).unwrap();
        assert!(error.contains("regular file"), "{name}: {error}");
    }
}

/// A bump follows the link and stops, so it did not make this release.
#[test]
fn a_configured_source_behind_a_linked_directory_is_still_refused() {
    let entry = "version_files=[{path='linked/app.txt', regex='app (.*)'}]\n";
    let r = project(entry, &[("stored/app.txt", "app 1.0.0\n")]);
    link(r.path(), "stored", "linked");
    commit_all(r.path(), "chore(release): 1.0.0");

    let output = tag(r.path(), &["HEAD", "--dry-run"]);

    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(
        error.contains("not a regular file: linked/app.txt"),
        "{error}"
    );
}
