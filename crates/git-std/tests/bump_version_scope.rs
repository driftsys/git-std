//! Which files give a bump its current version, and which ones it must be able to read.

mod version_file_support;
use version_file_support::*;

const PACKAGE_A: &str = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"a\"\n";

/// The version in this file is the one of the package.
#[test]
fn a_file_that_only_a_package_lists_is_no_version_of_the_root() {
    let config = |path: &str| {
        format!("{PACKAGE_A}[[packages.version_files]]\npath = \"{path}\"\nregex = '(\\S+)'\n")
    };
    let member = [
        ("Cargo.toml", WORKSPACE),
        ("m/Cargo.toml", INHERITED),
        ("n/Cargo.toml", PACKAGE),
        ("m/VERSION", "9.0.0\n"),
    ];
    let root = [
        ("package.json", "{\"version\": \"1.0.0\"}"),
        ("VERSION", "9.0.0\n"),
    ];
    for (path, files) in [("../m/VERSION", &member[..]), ("../VERSION", &root)] {
        let config = config(path);
        let files = [&[(".git-std.toml", config.as_str())], files].concat();
        let repo = repository(&files);
        git(repo.path(), &["tag", "-d", "v1.0.0"]);
        succeeds(repo.path(), &["bump"]);
        let tags = git(repo.path(), &["tag", "--points-at", "HEAD", "v*"]);
        assert_eq!(tags, "v1.1.0\n", "{path}");
    }
}

/// A comment can follow the header of a table.
#[test]
fn a_private_member_is_found_in_any_form_of_toml() {
    for manifest in [
        "[package] # internal\nname = \"m\"\nversion = \"0.3.0\"\npublish = false\n",
        "[ package ]\nname = \"m\"\nversion = \"0.3.0\"\n\"publish\" = false\n",
        "package = { name = \"m\", version = \"0.3.0\", publish = false }\n",
    ] {
        let repo = repository(&[
            ("Cargo.toml", WORKSPACE),
            ("m/Cargo.toml", manifest),
            ("m/VERSION", "0.3.0\n"),
            ("n/Cargo.toml", PACKAGE),
        ]);
        succeeds(repo.path(), &["bump", "--no-tag"]);
        assert_eq!(released(repo.path(), "m/Cargo.toml"), manifest);
        assert_eq!(released(repo.path(), "m/VERSION"), "0.3.0\n");
        succeeds(repo.path(), &["tag", "HEAD"]);
    }
}

/// The pattern can match more files than the ones with a version.
#[test]
fn a_binary_file_without_a_version_does_not_stop_the_bump() {
    let config = "[[version_files]]\npath = \"a/*\"\nregex = 'v=(.+)'\n";
    let repo = repository(&[(".git-std.toml", config), ("a/a.txt", "v=1.0.0\n")]);
    let path = repo.path();
    std::fs::write(path.join("a/logo.png"), b"\x89PNG\xff\xfe\x00").unwrap();
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", "feat: logo"]);
    let output = succeeds(path, &["bump"]);
    assert_eq!(released(path, "a/a.txt"), "v=1.1.0\n");
    assert!(text(&output.stderr).contains("a/logo.png"), "{output:?}");
}

/// This bump writes the files of all members, whatever the packages list.
#[test]
fn a_stable_bump_checks_each_file_that_it_writes() {
    let config = format!(
        "{PACKAGE_A}[[packages.version_files]]\npath = \"../n/Cargo.toml\"\n\
         regex = 'version = \"(.+)\"'\n"
    );
    let repo = repository(&[
        (".git-std.toml", &config),
        ("Cargo.toml", WORKSPACE),
        ("m/Cargo.toml", INHERITED),
        ("n/Cargo.toml", PACKAGE),
    ]);
    let path = repo.path();
    std::fs::write(path.join("n/VERSION"), b"\xff\xfe1\x00.\x000\x00.\x000\x00").unwrap();
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", "feat: add"]);
    let output = std_command(path, &["bump", "--stable", "--yes"]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(
        text(&output.stderr).contains("cannot read n/VERSION"),
        "{output:?}"
    );
    assert_eq!(git(path, &["branch", "--list", "stable*"]), "");
    assert_eq!(git(path, &["status", "--porcelain"]), "");
}

/// The preview of the update is not the update.
#[test]
fn a_warning_does_not_show_a_placeholder() {
    let manifest =
        format!("{WORKSPACE}[workspace.dependencies.n]\npath = \"n\"\nversion = \"1.0.0\"\n");
    let repo = repository(&[
        ("Cargo.toml", &manifest),
        ("m/Cargo.toml", INHERITED),
        ("n/Cargo.toml", PACKAGE),
    ]);
    let output = succeeds(repo.path(), &["bump"]);
    assert!(!text(&output.stderr).contains("preview"), "{output:?}");
}
