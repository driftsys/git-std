//! A `VERSION` file next to the manifest of an ecosystem.

mod tag_support;

use std::path::Path;

use tag_support::{git, ok, repo, tag};

const MONOREPO: &str = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"a\"\n";
const CRATE: &str = "[package]\nname = \"x\"\nversion = \"3.0.0\"\nedition = \"2021\"\n";
const CRATE_A: &str = "[package]\nname = \"a\"\nversion = \"1.0.0\"\nedition = \"2021\"\n";

/// A repository with `version` in the file `VERSION`, and `files`. The project
/// was released as 3.0.0 and the package `a` as 1.0.0. A new feature is in both.
fn released(config: &str, version: &str, files: &[(&str, &str)]) -> tempfile::TempDir {
    let r = repo(config, version, "chore: initial");
    let write = |name: &str, content: &str| {
        let path = r.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    };
    for (name, content) in files {
        write(name, content);
    }
    git(r.path(), &["add", "."]);
    git(r.path(), &["commit", "-m", "chore: add files"]);
    git(r.path(), &["tag", "v3.0.0"]);
    git(r.path(), &["tag", "a@1.0.0"]);
    write("a/new", "new\n");
    git(r.path(), &["add", "."]);
    git(r.path(), &["commit", "-m", "feat: add"]);
    r
}

/// Bump and return the standard output.
fn bump(root: &Path, args: &[&str]) -> Vec<u8> {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_git-std"))
        .current_dir(root)
        .arg("bump")
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("NPM_CONFIG_USERCONFIG", "/dev/null")
        .env("NPM_CONFIG_OFFLINE", "true")
        .env("CARGO_NET_OFFLINE", "true")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    output.stdout
}

/// A file of the release commit.
fn content(root: &Path, file: &str) -> String {
    git(root, &["show", &format!("HEAD:{file}")])
}

#[test]
fn a_bump_updates_the_file_next_to_each_manifest() {
    let json = "{\n  \"name\": \"x\",\n  \"version\": \"3.0.0\"\n}";
    let python = "[project]\nname = \"x\"\nversion = \"3.0.0\"";
    for (manifest, text) in [
        ("Cargo.toml", CRATE.trim_end()),
        ("package.json", json),
        ("deno.json", json),
        ("pyproject.toml", python),
        ("pubspec.yaml", "name: x\nversion: 3.0.0"),
        ("gradle.properties", "VERSION_NAME=3.0.0"),
    ] {
        let line = format!("{text}\n");
        let r = released("", "3.0.0\n", &[(manifest, &line), ("src/lib.rs", "")]);

        for option in ["--dry-run", "--no-tag"] {
            let output = bump(r.path(), &[option, "--format", "json"]);
            let output: serde_json::Value = serde_json::from_slice(&output).unwrap();
            let updated = output["updated_files"].as_array().unwrap();
            let file = updated.iter().find(|file| file["path"] == "VERSION");
            let file = file.unwrap_or_else(|| panic!("{option}: {output}"));
            assert_eq!(file["old_version"], "3.0.0", "{option}: {output}");
            assert_eq!(file["new_version"], "3.1.0", "{option}: {output}");
        }

        assert_eq!(content(r.path(), "VERSION"), "3.1.0", "{manifest}");
        assert_eq!(content(r.path(), manifest), text.replace("3.0.0", "3.1.0"));
        ok(tag(r.path(), &["HEAD"]));
    }
}

/// The manifest in the root can be a workspace without a version.
#[test]
fn a_monorepo_bump_updates_the_files_of_the_root_and_a_package() {
    let workspace = "[workspace]\nresolver = \"2\"\nmembers = [\"a\"]\n";
    for root in [workspace, &format!("{workspace}\n{CRATE}")] {
        let files = [
            ("Cargo.toml", root),
            ("src/lib.rs", ""),
            ("a/Cargo.toml", CRATE_A),
            ("a/VERSION", "1.0.0\n"),
            ("a/src/lib.rs", ""),
        ];
        let r = released(MONOREPO, "3.0.0\n", &files);

        bump(r.path(), &["--no-tag"]);

        assert_eq!(content(r.path(), "VERSION"), "3.1.0", "{root}");
        assert_eq!(content(r.path(), "a/VERSION"), "1.1.0");
        assert!(content(r.path(), "a/Cargo.toml").contains("version = \"1.1.0\""));
        ok(tag(r.path(), &["HEAD"]));
    }
}

/// Bumps of older releases of git-std did not update the file.
#[test]
fn a_bump_corrects_an_old_version_in_the_file() {
    let files = [("Cargo.toml", CRATE), ("src/lib.rs", "")];
    let r = released("", "1.2.0\n", &files);
    bump(r.path(), &["--no-tag"]);
    assert_eq!(content(r.path(), "VERSION"), "3.1.0");
    ok(tag(r.path(), &["HEAD"]));
}

#[test]
fn a_file_without_a_version_does_not_change() {
    let files = [("Cargo.toml", CRATE), ("src/lib.rs", "")];
    let r = released("", "see Cargo.toml\n", &files);
    bump(r.path(), &["--no-tag"]);
    assert_eq!(content(r.path(), "VERSION"), "see Cargo.toml");
}

/// A build can create such a file. It is not in the release.
#[test]
fn a_file_that_git_ignores_does_not_change() {
    let files = [
        ("Cargo.toml", CRATE),
        ("src/lib.rs", ""),
        (".gitignore", "VERSION\n"),
    ];
    let r = released("", "3.0.0\n", &files);
    git(r.path(), &["rm", "--quiet", "--cached", "VERSION"]);
    git(r.path(), &["commit", "--quiet", "--amend", "--no-edit"]);

    bump(r.path(), &["--no-tag"]);

    let version = std::fs::read_to_string(r.path().join("VERSION")).unwrap();
    assert_eq!(version, "3.0.0\n");
    assert_eq!(git(r.path(), &["status", "--porcelain"]), "");
    ok(tag(r.path(), &["HEAD"]));
}

/// Some file systems find such a file or directory under the name `VERSION`.
#[test]
fn a_name_in_lower_case_does_not_count() {
    for name in ["version", "version/file"] {
        let files = [("Cargo.toml", CRATE), ("src/lib.rs", "")];
        let r = released("", "3.0.0\n", &files);
        git(r.path(), &["rm", "--quiet", "VERSION"]);
        let path = r.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "1.0.0\n").unwrap();
        git(r.path(), &["add", "."]);
        git(r.path(), &["commit", "--quiet", "--amend", "--no-edit"]);

        bump(r.path(), &["--no-tag"]);

        assert_eq!(std::fs::read_to_string(path).unwrap(), "1.0.0\n");
        assert_eq!(git(r.path(), &["status", "--porcelain"]), "");
    }
}

#[test]
fn a_directory_with_the_name_does_not_count() {
    let files = [("Cargo.toml", CRATE), ("src/lib.rs", "")];
    let r = released("", "3.0.0\n", &files);
    git(r.path(), &["rm", "--quiet", "VERSION"]);
    std::fs::create_dir(r.path().join("VERSION")).unwrap();
    std::fs::write(r.path().join("VERSION/file"), "1.0.0\n").unwrap();
    git(r.path(), &["add", "."]);
    git(r.path(), &["commit", "--quiet", "--amend", "--no-edit"]);

    let mut command = assert_cmd::Command::cargo_bin("git-std").unwrap();
    let output = command.arg("bump").current_dir(r.path()).assert().success();

    let text = String::from_utf8_lossy(&output.get_output().stderr).to_string();
    assert!(!text.contains("VERSION"), "{text}");
}

/// The pattern in the configuration decides what changes in the file.
#[test]
fn a_file_in_the_configuration_is_updated_once() {
    for path in ["VERSION", "./VERSION"] {
        let config = format!("[[version_files]]\npath = \"{path}\"\nregex = '(.+)'\n");
        let files = [("Cargo.toml", CRATE), ("src/lib.rs", "")];
        let r = released(&config, "3.0.0\n", &files);

        let output = bump(r.path(), &["--no-tag", "--format", "json"]);

        let output: serde_json::Value = serde_json::from_slice(&output).unwrap();
        let updated = output["updated_files"].as_array().unwrap().iter();
        let count = updated
            .filter(|file| file["path"].as_str().unwrap().ends_with("VERSION"))
            .count();
        assert_eq!(count, 1, "{output}");
        assert_eq!(content(r.path(), "VERSION"), "3.1.0");
        ok(tag(r.path(), &["HEAD"]));
    }
}

#[test]
fn a_pattern_can_keep_a_prefix() {
    let config = "[[version_files]]\npath = \"VERSION\"\nregex = 'v(.+)'\n";
    let files = [("Cargo.toml", CRATE), ("src/lib.rs", "")];
    let r = released(config, "v3.0.0\n", &files);

    let plan = bump(r.path(), &["--dry-run", "--format", "json"]);
    let plan: serde_json::Value = serde_json::from_slice(&plan).unwrap();
    let updated = plan["updated_files"].as_array().unwrap();
    let file = updated.iter().find(|file| file["path"] == "VERSION");
    assert_eq!(file.unwrap()["old_version"], "3.0.0", "{plan}");
    bump(r.path(), &["--no-tag"]);
    assert_eq!(content(r.path(), "VERSION"), "v3.1.0");
    ok(tag(r.path(), &["HEAD"]));
}

#[test]
fn a_pattern_of_a_package_can_keep_a_prefix() {
    let config =
        format!("{MONOREPO}[[packages.version_files]]\npath = \"VERSION\"\nregex = 'v(.+)'\n");
    let files = [
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"a\"]\n",
        ),
        ("a/Cargo.toml", CRATE_A),
        ("a/VERSION", "v1.0.0\n"),
        ("a/src/lib.rs", ""),
    ];
    let r = released(&config, "3.0.0\n", &files);
    bump(r.path(), &["--no-tag"]);
    assert_eq!(content(r.path(), "a/VERSION"), "v1.1.0");
    ok(tag(r.path(), &["HEAD"]));
}

#[test]
fn a_tracked_file_counts_although_a_pattern_ignores_it() {
    let files = [
        ("Cargo.toml", CRATE),
        ("src/lib.rs", ""),
        (".gitignore", "VERSION\n"),
    ];
    let r = released("", "3.0.0\n", &files);
    bump(r.path(), &["--no-tag"]);
    assert_eq!(content(r.path(), "VERSION"), "3.1.0");
}

/// Without a release tag, the highest version in the files counts.
#[test]
fn a_first_release_starts_from_the_highest_version() {
    for (version, first, next) in [("5.0.0", "v5.0.0", "v5.1.0"), ("1.0.0", "v3.0.0", "v3.1.0")] {
        for (args, expected) in [(&["--first-release"][..], first), (&[], next)] {
            let files = [("Cargo.toml", CRATE), ("src/lib.rs", "")];
            let r = released("", version, &files);
            git(r.path(), &["tag", "--delete", "v3.0.0", "a@1.0.0"]);

            bump(r.path(), args);

            assert_eq!(git(r.path(), &["tag"]), expected);
            let new = expected.trim_start_matches('v');
            assert_eq!(content(r.path(), "VERSION"), new);
            assert!(content(r.path(), "Cargo.toml").contains(new));
        }
    }
}
