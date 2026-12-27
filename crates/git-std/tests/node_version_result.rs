//! The version in `package.json` after npm or yarn ended without an error.
//!
//! `node_tool_support` has the programs in place of npm and yarn.
#![cfg(unix)]

mod node_tool_support;
mod version_file_support;

use std::path::Path;

use node_tool_support::{WRITE, std_with};
use version_file_support::{git, released, repository, text};

const PACKAGE_JSON: &str = "{\n  \"name\": \"root\",\n  \"version\": \"1.0.0\"\n}\n";
const CALVER: &str = "scheme = \"calver\"\n[versioning]\ncalver_format = \"FORMAT\"\n";
const MANAGERS: [(&str, &str); 2] = [("npm", "package-lock.json"), ("yarn", "yarn.lock")];

/// The commit has exactly `version`, and `git std tag` accepts it.
fn assert_released(repo: &Path, output: &std::process::Output, version: &str) {
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let expected = PACKAGE_JSON.replace("1.0.0", version);
    assert_eq!(released(repo, "package.json"), expected);
    let tag = std_with(repo, &["tag", "HEAD", "--dry-run"], "").0;
    assert_eq!(tag.status.code(), Some(0), "{tag:?}");
}

/// `npm version` changes `2026.12.27.0` to `2026.12.2-7.0`, `2027.01.0` to `2027.1.0`, and
/// removes the build metadata. Its scripts would get this version too.
#[test]
fn npm_version_does_not_run_for_a_version_that_it_would_change() {
    for (format, version) in [
        ("YYYY.MM.DD.PATCH", "2026.12.27.0"),
        ("YYYY.0M.PATCH", "2027.01.0"),
        ("", "1.1.0+build.5"),
    ] {
        let config = match format {
            "" => String::new(),
            _ => CALVER.replace("FORMAT", format),
        };
        let repo = repository(&[
            (".git-std.toml", &config),
            ("package.json", PACKAGE_JSON),
            ("package-lock.json", "{}\n"),
        ]);
        let args = ["bump", "--release-as", version];
        let other = "new=2.2.2; ".to_string() + WRITE;

        let (output, calls) = std_with(repo.path(), &args, &other);

        assert_released(repo.path(), &output, version);
        assert_eq!(
            calls,
            "npm install --package-lock-only --save --no-workspaces\n"
        );
        let message = format!(
            "package.json: npm cannot write {version} \u{2014} using built-in version update\n"
        );
        let error = text(&output.stderr);
        assert!(error.contains(&message), "{error}");
    }
}

#[test]
fn the_warning_tells_that_the_version_scripts_do_not_run() {
    for (scripts, runs) in [
        ("{\"preversion\": \"a\"}", false),
        ("{\"version\": \"a\"}", false),
        ("{\"postversion\": \"a\", \"x\": \"\\ud800\"}", false),
        ("{\"build\": \"a\"}", true),
        ("[]", true),
    ] {
        let config = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"a\"\n\
            scheme = \"calver\"\n";
        let config = format!("versioning.calver_format = \"YYYY.MM.DD.PATCH\"\n{config}");
        let manifest =
            PACKAGE_JSON.replace("\"1.0.0\"", &format!("\"1.0.0\", \"scripts\": {scripts}"));
        let repo = repository(&[(".git-std.toml", &config), ("a/package.json", &manifest)]);

        let (output, calls) = std_with(repo.path(), &["bump"], WRITE);

        assert_eq!(output.status.code(), Some(0), "{output:?}");
        assert_eq!(calls, "", "{scripts}");
        let error = text(&output.stderr);
        assert!(
            error.contains("warning: a/package.json: npm cannot write 2"),
            "{error}"
        );
        let message = "using built-in version update, the version scripts do not run\n";
        assert_eq!(error.contains(message), !runs, "{scripts}: {error}");
    }
}

#[test]
fn npm_gets_a_prerelease_version() {
    let repo = repository(&[
        ("package.json", PACKAGE_JSON),
        ("package-lock.json", "{}\n"),
    ]);
    let args = ["bump", "--release-as", "1.1.0-rc.0"];

    let (output, calls) = std_with(repo.path(), &args, WRITE);

    assert_released(repo.path(), &output, "1.1.0-rc.0");
    assert!(
        calls.starts_with("npm version 1.1.0-rc.0 --no-git-tag-version "),
        "{calls}"
    );
    assert!(!text(&output.stderr).contains("built-in"), "{output:?}");
}

/// With the setting `save=false`, npm writes no lock file without the option.
#[test]
fn a_save_setting_does_not_stop_the_update_of_the_lock_file() {
    let repo = repository(&[
        ("package.json", PACKAGE_JSON),
        ("package-lock.json", "{}\n"),
    ]);
    let (output, calls) = std_with(repo.path(), &["bump"], WRITE);
    assert_released(repo.path(), &output, "1.1.0");
    assert!(
        calls.ends_with("\nnpm install --package-lock-only --save --no-workspaces\n"),
        "{calls}"
    );
}

/// yarn 1 writes the version as it is.
#[test]
fn yarn_gets_each_version() {
    let config = CALVER.replace("FORMAT", "YYYY.0M.PATCH");
    let repo = repository(&[
        (".git-std.toml", &config),
        ("package.json", PACKAGE_JSON),
        ("yarn.lock", ""),
    ]);
    let args = ["bump", "--release-as", "2027.01.0"];

    let (output, calls) = std_with(repo.path(), &args, WRITE);

    assert_released(repo.path(), &output, "2027.01.0");
    assert!(
        calls.starts_with("yarn version --new-version 2027.01.0 "),
        "{calls}"
    );
    assert!(!text(&output.stderr).contains("built-in"), "{output:?}");
}

/// A `version` script or a setting can cause this.
#[test]
fn another_version_from_the_package_manager_is_corrected() {
    for (tool, lock) in MANAGERS {
        for action in [&format!("new=9.9.9; {WRITE}"), "true"] {
            let repo = repository(&[("package.json", PACKAGE_JSON), (lock, "")]);

            let (output, _) = std_with(repo.path(), &["bump"], action);

            assert_released(repo.path(), &output, "1.1.0");
            let error = text(&output.stderr);
            let message = format!(
                "warning: package.json: {tool} version did not write 1.1.0 \u{2014} using built-in version update"
            );
            assert!(error.contains(&message), "{error}");
            let line = error.lines().find(|line| line.contains("package.json  "));
            assert!(line.unwrap().ends_with("1.0.0 \u{2192} 1.1.0"), "{error}");
        }
    }
}

#[test]
fn the_right_version_from_the_package_manager_stays() {
    for (_, lock) in MANAGERS {
        let repo = repository(&[("package.json", PACKAGE_JSON), (lock, "")]);
        let (output, calls) = std_with(repo.path(), &["bump"], WRITE);
        assert_released(repo.path(), &output, "1.1.0");
        assert!(calls.contains(" 1.1.0 --no-git-tag-version"), "{calls}");
        assert!(!text(&output.stderr).contains("built-in"), "{output:?}");
    }
}

#[test]
fn a_file_without_a_version_after_the_package_manager_stops_the_bump() {
    for (tool, lock) in MANAGERS {
        let no_version = "it has no version that the built-in update can replace";
        for (action, cause) in [
            ("echo {} > package.json", no_version),
            ("echo '{' > package.json", "it is not a valid JSON file"),
            ("rm package.json", no_version),
        ] {
            for exit in ["exit 0", "exit 1"] {
                let repo = repository(&[("package.json", PACKAGE_JSON), (lock, "")]);
                let path = repo.path();
                let refs = git(path, &["for-each-ref"]);

                let (output, _) = std_with(path, &["bump"], &format!("{action}; {exit}"));

                assert_eq!(output.status.code(), Some(2), "{tool} {action}: {output:?}");
                let error = text(&output.stderr);
                let message = format!("cannot write package.json: {cause}");
                assert!(error.contains(&message), "{error}");
                assert_eq!(git(path, &["for-each-ref"]), refs);
            }
        }
    }
}
