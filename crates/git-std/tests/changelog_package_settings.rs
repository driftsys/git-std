//! `git std changelog` uses the changelog settings of a package, as
//! `git std bump` does.

use std::path::Path;
use std::process::Command;

/// `core` overrides each changelog setting, `plain` none, and `titled` and
/// `sectioned` only one.
const CONFIG: &str = r#"monorepo = true
[changelog]
title = "Root changes"
hidden = ["docs"]
bug_url = "https://root.example/%s"
[changelog.sections]
feat = "RootFeat"
fix = "RootFix"
docs = "RootDocs"

[[packages]]
name = "core"
path = "core"
[packages.changelog]
title = "Core changes"
hidden = ["feat"]
bug_url = "https://core.example/%s"
[packages.changelog.sections]
docs = "CoreDocs"
fix = "CoreFix"
feat = "CoreFeat"

[[packages]]
name = "plain"
path = "plain"

[[packages]]
name = "titled"
path = "titled"
[packages.changelog]
title = "Titled changes"

[[packages]]
name = "sectioned"
path = "sectioned"
[packages.changelog.sections]
fix = "OwnFix"
docs = "OwnDocs"
"#;

const PACKAGES: [&str; 4] = ["core", "plain", "titled", "sectioned"];

/// Run a program without the Git configuration of the user and of the system. All
/// commits have the same date, so each repository has the same commit ids.
fn run(program: impl AsRef<std::ffi::OsStr>, dir: &Path, args: &[&str]) -> String {
    let output = Command::new(program)
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_STD_NO_UPDATE_CHECK", "1")
        .env("GIT_AUTHOR_DATE", "2026-01-01T00:00:00Z")
        .env("GIT_COMMITTER_DATE", "2026-01-01T00:00:00Z")
        .output()
        .unwrap();
    assert!(output.status.success(), "{args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap()
}

fn git_std(dir: &Path, args: &[&str]) -> String {
    run(assert_cmd::cargo::cargo_bin("git-std"), dir, args)
}

/// A repository in which each package has a `feat`, a `fix` and a `docs` commit
/// since its release 1.0.0.
fn repository() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let git = |args: &[&str]| run("git", path, args);
    git(&["init", "--quiet", "--initial-branch=main", "--template="]);
    git(&["config", "core.excludesFile", "/dev/null"]);
    git(&["config", "user.name", "Test"]);
    git(&["config", "user.email", "test@test.com"]);
    std::fs::write(path.join(".git-std.toml"), CONFIG).unwrap();
    for package in PACKAGES {
        std::fs::create_dir(path.join(package)).unwrap();
        std::fs::write(path.join(package).join("file"), "").unwrap();
    }
    git(&["add", "."]);
    git(&["commit", "--quiet", "-m", "chore: initialize"]);
    git(&["tag", "v1.0.0"]);
    for package in PACKAGES {
        git(&["tag", &format!("{package}@1.0.0")]);
    }
    for kind in ["feat", "fix", "docs"] {
        for package in PACKAGES {
            std::fs::write(path.join(package).join("file"), kind).unwrap();
            let message = format!("{kind}: change {package}\n\nRefs: PROJ-1");
            git(&["commit", "--quiet", "--all", "-m", &message]);
        }
    }
    dir
}

/// The changelog without the version heading, which differs between an unreleased
/// and a released version.
fn content(changelog: &str) -> String {
    let lines = changelog.lines().filter(|line| !line.starts_with("## "));
    let lines: Vec<&str> = lines.collect();
    lines.join("\n").trim().to_string()
}

fn package_changelogs(repository: &Path) -> [String; 4] {
    PACKAGES.map(|package| {
        let file = repository.join(package).join("CHANGELOG.md");
        content(&std::fs::read_to_string(file).unwrap())
    })
}

#[test]
fn changelog_and_bump_use_the_settings_of_the_package() {
    let bumped = repository();
    git_std(bumped.path(), &["bump"]);
    let expected = package_changelogs(bumped.path());
    let titles = |changelog: &str| -> Vec<String> {
        let lines = changelog.lines().filter(|line| line.starts_with('#'));
        lines.map(str::to_string).collect()
    };
    for (changelog, expected_titles, url) in [
        (
            &expected[0],
            ["# Core changes", "### CoreDocs", "### CoreFix"],
            "https://core.example/PROJ-1",
        ),
        (
            &expected[1],
            ["# Root changes", "### RootFeat", "### RootFix"],
            "https://root.example/PROJ-1",
        ),
        (
            &expected[2],
            ["# Titled changes", "### RootFeat", "### RootFix"],
            "https://root.example/PROJ-1",
        ),
    ] {
        assert_eq!(titles(changelog), expected_titles);
        assert!(changelog.contains(url), "{changelog}");
    }
    // The type `docs` is hidden by the root.
    assert_eq!(titles(&expected[3]), ["# Root changes", "### OwnFix"]);
    assert!(expected[3].contains("https://root.example/PROJ-1"));

    let full = repository();
    git_std(full.path(), &["changelog", "--full", "-w"]);
    assert_eq!(package_changelogs(full.path()), expected);
    // The root changelog keeps the settings of the root.
    let root = std::fs::read_to_string(full.path().join("CHANGELOG.md")).unwrap();
    let root = content(&root);
    assert_eq!(
        titles(&root),
        ["# Root changes", "### RootFeat", "### RootFix"]
    );
    assert!(root.contains("https://root.example/PROJ-1"), "{root}");
    assert!(!root.contains("core.example"), "{root}");

    // Standard output has the same sections, without the titles of the packages.
    let sections = expected.each_ref().map(|changelog| {
        let (_, sections) = changelog.split_once('\n').unwrap();
        sections.trim()
    });
    let output = git_std(repository().path(), &["changelog", "--full"]);
    for sections in sections {
        assert!(content(&output).contains(sections), "{output}");
    }

    let single = repository();
    for package in PACKAGES {
        git_std(single.path(), &["changelog", "--package", package, "-w"]);
    }
    assert_eq!(package_changelogs(single.path()), expected);

    for (package, sections) in PACKAGES.iter().zip(sections) {
        let output = git_std(single.path(), &["changelog", "--package", package]);
        assert_eq!(content(&output), sections);
    }
}
