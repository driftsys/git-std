//! A workspace that lists its own root as a member.

mod tag_support;

use std::path::Path;

use tag_support::{git, ok, repo, tag};

const CRATE: &str = "[package]\nname = \"r\"\nversion = \"3.0.0\"\nedition = \"2021\"\n";
const CRATE_A: &str = "[package]\nname = \"a\"\nversion = \"1.0.0\"\nedition = \"2021\"\n";
const JSON_A: &str = "{\"name\": \"a\", \"version\": \"1.0.0\"}\n";

fn cargo(members: &str) -> String {
    format!("[workspace]\nresolver = \"2\"\nmembers = [{members}]\n\n{CRATE}")
}

/// A repository with the root at 3.0.0, the package `a` at 1.0.0 in `a`, and a
/// new feature in `changed`.
fn released(config: &str, files: &[(&str, &str)], changed: &str) -> tempfile::TempDir {
    let r = repo(config, "3.0.0\n", "chore: initial");
    git(r.path(), &["rm", "--quiet", "VERSION"]);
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
    write(changed, "new\n");
    git(r.path(), &["add", "."]);
    git(r.path(), &["commit", "-m", "feat: add"]);
    r
}

/// Bump and return the tags of the release.
fn bump(root: &Path) -> Vec<String> {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_git-std"))
        .current_dir(root)
        .arg("bump")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("NPM_CONFIG_USERCONFIG", "/dev/null")
        .env("NPM_CONFIG_OFFLINE", "true")
        .env("CARGO_NET_OFFLINE", "true")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let tags = git(root, &["tag", "--points-at", "HEAD"]);
    tags.lines().map(String::from).collect()
}

/// The version of the root is the one of this package.
#[test]
fn the_root_is_not_a_discovered_package() {
    let npm = "{\"name\": \"r\", \"version\": \"3.0.0\", \"workspaces\": [\".\", \"a\"]}\n";
    let deno = "{\"name\": \"r\", \"version\": \"3.0.0\", \"workspace\": [\"./\", \"a\"]}\n";
    for (manifest, root, package) in [
        ("Cargo.toml", cargo("\".\", \"a\"").as_str(), CRATE_A),
        ("Cargo.toml", &cargo("\"./\", \"a\""), CRATE_A),
        ("package.json", npm, JSON_A),
        ("deno.json", deno, JSON_A),
        ("deno.json", &deno.replace("./", "."), JSON_A),
    ] {
        let in_a = format!("a/{manifest}");
        let files = [
            (manifest, root),
            (in_a.as_str(), package),
            ("src/lib.rs", ""),
            ("a/src/lib.rs", ""),
        ];
        for (changed, expected) in [("new", &["v3.1.0"][..]), ("a/new", &["a@1.1.0", "v3.1.0"])] {
            let r = released("monorepo = true\n", &files, changed);
            assert_eq!(bump(r.path()), expected, "{root}");
            ok(tag(r.path(), &["HEAD"]));
        }
    }
}

#[test]
fn a_monorepo_needs_another_package() {
    let files = [
        ("Cargo.toml", &*cargo("\".\"")),
        ("src/lib.rs", ""),
        ("crates/x/package.json", JSON_A),
    ];
    let r = released("monorepo = true\n", &files, "new");
    let mut command = assert_cmd::Command::cargo_bin("git-std").unwrap();
    let output = command.arg("bump").current_dir(r.path()).assert().failure();
    let text = String::from_utf8_lossy(&output.get_output().stderr).to_string();
    assert!(text.contains("no packages found"), "{text}");
    assert_eq!(git(r.path(), &["tag", "--points-at", "HEAD"]), "");
}

#[test]
fn git_std_tag_accepts_the_root_as_a_member() {
    let files = [("Cargo.toml", &*cargo("\".\"")), ("src/lib.rs", "")];
    let r = released("", &files, "new");
    assert_eq!(bump(r.path()), ["v3.1.0"]);
    ok(tag(r.path(), &["HEAD"]));
}

/// The configuration can still give the root its own package version.
#[test]
fn a_configured_package_in_the_root_has_its_own_tag() {
    let config = "monorepo = true\n[[packages]]\nname = \"r\"\npath = \".\"\n";
    let files = [
        ("Cargo.toml", &*cargo("\".\", \"a\"")),
        ("src/lib.rs", ""),
        ("a/Cargo.toml", CRATE_A),
        ("a/src/lib.rs", ""),
    ];
    let r = released(config, &files, "new");
    git(r.path(), &["tag", "r@3.0.0", "HEAD~1"]);
    assert_eq!(bump(r.path()), ["r@3.1.0", "v3.1.0"]);
}

const WITH_ROOT: &str = "\".\", \"a\"";

/// A Cargo workspace with these members, a crate in the root and one in `a`.
fn workspace(config: &str, members: &str) -> tempfile::TempDir {
    let files = [
        ("Cargo.toml", &*cargo(members)),
        ("src/lib.rs", ""),
        ("a/Cargo.toml", CRATE_A),
        ("a/src/lib.rs", ""),
    ];
    released(config, &files, "a/new")
}

fn git_std(root: &Path, args: &[&str]) -> std::process::Output {
    let mut command = assert_cmd::Command::cargo_bin("git-std").unwrap();
    command.args(args).current_dir(root).output().unwrap()
}

#[test]
fn the_name_of_the_root_package_is_a_scope() {
    let package = "[[packages]]\nname = \"a\"\npath = \"a\"\n";
    for (config, members, is_scope) in [
        ("", WITH_ROOT, true),
        ("", "\"a\", \".\"", true),
        ("scopes = \"auto\"\n", WITH_ROOT, true),
        ("scopes = [\"x\"]\n", WITH_ROOT, true),
        (package, WITH_ROOT, false),
        ("", "\"a\"", false),
    ] {
        let config = format!("monorepo = true\nstrict = true\n{config}");
        let r = workspace(&config, members);
        for (scope, expected) in [("r", is_scope), ("a", true), ("unknown", false)] {
            let output = git_std(r.path(), &["lint", &format!("feat({scope}): add")]);
            assert_eq!(
                output.status.success(),
                expected,
                "{config}{members} {scope}"
            );
        }
    }
}

#[test]
fn the_context_shows_the_name_of_the_root_package() {
    let r = workspace("monorepo = true\nscopes = \"auto\"\n", WITH_ROOT);
    let output = git_std(r.path(), &["--context"]);
    let text = String::from_utf8(output.stdout).unwrap();
    let names = text.lines().find(|line| line.contains("Other:"));
    let names = names.unwrap_or_else(|| panic!("{text}"));
    assert_eq!(
        names.split_whitespace().collect::<Vec<_>>(),
        ["Other:", "r,", "a"]
    );
}

#[test]
fn the_changelog_of_each_other_package_is_written() {
    let r = workspace("monorepo = true\n", WITH_ROOT);
    let output = git_std(r.path(), &["changelog", "--full", "-w"]);
    assert!(output.status.success(), "{output:?}");
    assert!(r.path().join("CHANGELOG.md").exists());
    assert!(r.path().join("a/CHANGELOG.md").exists());

    let output = git_std(r.path(), &["changelog", "--package", "r"]);
    let text = String::from_utf8_lossy(&output.stderr).to_string();
    assert!(text.contains("unknown package: r"), "{text}");
}

#[test]
fn the_bump_reports_the_manifest_of_the_root_once() {
    for config in ["monorepo = true\n", ""] {
        let r = workspace(config, WITH_ROOT);
        let output = git_std(r.path(), &["bump"]);
        assert!(output.status.success(), "{output:?}");
        let text = String::from_utf8_lossy(&output.stderr).to_string();
        let lines = text
            .lines()
            .filter(|line| line.trim().starts_with("Cargo.toml "));
        assert_eq!(lines.count(), 1, "{text}");
    }
}
