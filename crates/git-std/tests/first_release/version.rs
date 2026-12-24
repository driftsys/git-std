//! The first release of a project or package that has a version, but no release
//! tag.

use std::path::Path;

use super::monorepo_support::{
    BOTH, CARGO_A, CARGO_B, CARGO_ROOT, bump, cargo, git, repository, versions,
};

const CRATE: &str = "[package]\nname = \"x\"\nversion = \"3.0.0\"\nedition = \"2021\"\n";

/// A repository without tags, with one package, `files` and a `feat` commit.
fn untagged(config: &str, files: &[(&str, &str)]) -> tempfile::TempDir {
    let files = [&[(".git-std.toml", config)], files].concat();
    let repo = repository(&files, "feat: add", &["change"]);
    remove_tags(repo.path(), &["v3.0.0", "a@1.0.0", "b@2.0.0"]);
    repo
}

fn remove_tags(repo: &Path, tags: &[&str]) {
    git(repo, &[&["tag", "--delete"], tags].concat());
}

fn tags(repo: &Path) -> Vec<String> {
    let tags = git(repo, &["tag", "--points-at", "HEAD"]);
    tags.lines().map(String::from).collect()
}

#[test]
fn the_version_file_gives_the_current_version() {
    let custom = "[[version_files]]\npath = \"app.txt\"\nregex = 'v=(\\S+)'\n";
    let cases: [(&str, &str, &str); 4] = [
        ("", "Cargo.toml", CRATE),
        ("", "VERSION", "3.0.0\n"),
        ("", "package.json", "{\n  \"version\": \"3.0.0\"\n}\n"),
        (custom, "app.txt", "v=3.0.0\n"),
    ];
    for (config, file, content) in cases {
        let repo = untagged(config, &[(file, content), ("src/lib.rs", "")]);

        let text = bump(repo.path(), &[]);

        assert_eq!(tags(repo.path()), ["v3.1.0"], "{file}: {text}");
        assert!(text.contains("3.0.0 \u{2192} 3.1.0"), "{text}");
        let written = git(repo.path(), &["show", &format!("HEAD:{file}")]);
        assert_eq!(written, content.replace("3.0.0", "3.1.0"));
    }
}

#[test]
fn options_start_from_the_version_file() {
    let patch = "scheme = \"patch\"\n";
    for (config, args, tag) in [
        ("", &["--first-release"][..], "v3.0.0"),
        ("", &["--release-as", "major"], "v4.0.0"),
        ("", &["--prerelease", "rc"], "v3.1.0-rc.0"),
        (patch, &[], "v3.0.1"),
    ] {
        let repo = untagged(config, &[("VERSION", "3.0.0\n")]);
        bump(repo.path(), args);
        assert_eq!(tags(repo.path()), [tag], "{args:?}");
    }
}

#[test]
fn a_stable_branch_starts_from_the_version_file() {
    let repo = untagged("", &[("VERSION", "3.0.0\n")]);
    bump(repo.path(), &["--stable"]);
    git(repo.path(), &["rev-parse", "--verify", "stable-v3.0"]);
    assert_eq!(tags(repo.path()), ["v4.0.0"]);
}

#[test]
fn each_version_in_a_custom_file_counts() {
    let config = "[[version_files]]\npath = \"app.txt\"\nregex = 'a=(\\S+)'\n\
        [[version_files]]\npath = \"app.txt\"\nregex = 'b=(\\S+)'\n";
    let repo = untagged(config, &[("app.txt", "a=3.0.0\nb=9.0.0\n")]);
    bump(repo.path(), &[]);
    let file = git(repo.path(), &["show", "HEAD:app.txt"]);
    assert_eq!(file, "a=9.1.0\nb=9.1.0\n");
}

/// With `--stable`, all files get the same version, also in monorepo mode.
#[test]
fn a_stable_branch_does_not_lower_the_version_of_a_package() {
    let b = CARGO_B.replace("2.0.0", "7.0.0");
    let files = cargo(&[("crates/b/Cargo.toml", &b)]);
    let repo = repository(&files, "feat: add", &BOTH);
    remove_tags(repo.path(), &["v3.0.0", "a@1.0.0", "b@2.0.0"]);
    bump(repo.path(), &["--stable"]);
    let manifest = versions(repo.path(), "crates/b/Cargo.toml");
    assert_eq!(manifest, ["version = \"8.0.0\""]);
}

/// An old breaking change does not matter.
#[test]
fn an_initial_release_keeps_the_version() {
    for scheme in ["semver", "patch"] {
        let config = format!("scheme = \"{scheme}\"\n");
        let repo = untagged(&config, &[("VERSION", "3.0.0\n")]);
        git(
            repo.path(),
            &["commit", "--quiet", "--allow-empty", "-m", "feat!: x"],
        );
        bump(repo.path(), &["--first-release"]);
        assert_eq!(tags(repo.path()), ["v3.0.0"], "{scheme}");
    }
}

/// Then no file changes, and the release commit is empty.
#[test]
fn an_initial_release_without_a_changelog_is_committed() {
    let repo = untagged("", &[("VERSION", "3.0.0\n")]);
    bump(repo.path(), &["--first-release", "--skip-changelog"]);
    assert_eq!(tags(repo.path()), ["v3.0.0"]);
    let subject = git(repo.path(), &["log", "-1", "--format=%s", "v3.0.0"]);
    assert_eq!(subject.trim(), "chore(release): 3.0.0");
}

/// The build number of a Flutter project is not a part of its version.
#[test]
fn a_build_number_is_not_repeated() {
    for (args, tag, version) in [
        (&["--first-release"][..], "v3.0.0", "version: 3.0.0+43"),
        (&[], "v3.1.0", "version: 3.1.0+43"),
    ] {
        let repo = untagged("", &[("pubspec.yaml", "name: x\nversion: 3.0.0+42\n")]);
        bump(repo.path(), args);
        assert_eq!(tags(repo.path()), [tag]);
        assert_eq!(versions(repo.path(), "pubspec.yaml"), [version]);
    }
}

/// The highest version counts, so that no file gets a lower one.
#[test]
fn no_version_file_gets_a_lower_version() {
    let config = "[[version_files]]\npath = \"app.txt\"\nregex = 'v=(\\S+)'\n";
    let files = [("VERSION", "3.0.0\n"), ("app.txt", "v=3.2.0\n")];
    let repo = untagged(config, &files);
    bump(repo.path(), &[]);
    assert_eq!(tags(repo.path()), ["v3.3.0"]);
}

#[test]
fn a_release_tag_takes_priority_over_the_version_file() {
    let repo = untagged("", &[("VERSION", "3.0.0\n")]);
    git(repo.path(), &["tag", "v1.0.0", "HEAD~1"]);
    bump(repo.path(), &[]);
    assert_eq!(tags(repo.path()), ["v1.1.0"]);
}

#[test]
fn the_tag_of_a_package_takes_priority_over_its_version_file() {
    let b = CARGO_B.replace("2.0.0", "7.0.0");
    let files = cargo(&[("crates/b/Cargo.toml", &b)]);
    let repo = repository(&files, "feat: add", &BOTH);
    bump(repo.path(), &[]);
    assert_eq!(tags(repo.path()), ["a@1.1.0", "b@2.1.0", "v3.1.0"]);
}

/// The package `b` changes only because it depends on `a`.
#[test]
fn a_release_tag_of_a_dependent_package_takes_priority() {
    let b = format!("{CARGO_B}\n[dependencies]\na = {{ workspace = true }}\n");
    let b = b.replace("2.0.0", "7.0.0");
    let files = cargo(&[("crates/b/Cargo.toml", &b)]);
    let repo = repository(&files, "feat: add", &BOTH[..1]);
    bump(repo.path(), &[]);
    let tags = git(repo.path(), &["tag", "--points-at", "HEAD"]);
    assert!(tags.contains("b@2.0.1"), "{tags}");
}

/// Then there is no first release. The bump must not leave a commit without a
/// tag, and the patch scheme refuses a breaking change.
#[test]
fn an_initial_release_needs_a_project_without_a_release_tag() {
    let options = ["bump", "--first-release", "--skip-changelog"];
    for (config, commit, code) in [("", "feat: b", 2), ("scheme = \"patch\"\n", "feat!: b", 1)] {
        let repo = untagged(config, &[("VERSION", "3.0.0\n")]);
        git(repo.path(), &["tag", "v3.0.0"]);
        git(
            repo.path(),
            &["commit", "--quiet", "--allow-empty", "-m", commit],
        );
        let head = git(repo.path(), &["rev-parse", "HEAD"]);

        let mut command = assert_cmd::Command::cargo_bin("git-std").unwrap();
        command
            .args(options)
            .current_dir(repo.path())
            .assert()
            .code(code);

        assert_eq!(git(repo.path(), &["rev-parse", "HEAD"]), head);
    }
}

#[test]
fn a_given_level_takes_priority_over_an_initial_release() {
    for scheme in ["semver", "patch"] {
        let config = format!("scheme = \"{scheme}\"\n");
        let repo = untagged(&config, &[("VERSION", "3.0.0\n")]);
        bump(repo.path(), &["--first-release", "--release-as", "patch"]);
        assert_eq!(tags(repo.path()), ["v3.0.1"], "{scheme}");
    }
}

/// The changelog must not link to a tag that does not exist.
#[test]
fn there_is_no_previous_release() {
    let repo = untagged("", &[("VERSION", "3.0.0\n")]);
    let url = "https://github.com/o/r.git";
    git(repo.path(), &["remote", "add", "origin", url]);
    bump(repo.path(), &[]);
    let changelog = git(repo.path(), &["show", "HEAD:CHANGELOG.md"]);
    assert!(changelog.contains("3.1.0"), "{changelog}");
    assert!(!changelog.contains("v3.0.0"), "{changelog}");
}

#[test]
fn a_project_without_a_version_starts_at_the_default() {
    for file in ["other", "VERSION"] {
        let repo = untagged("", &[(file, "not a version\n")]);
        bump(repo.path(), &[]);
        assert_eq!(tags(repo.path()), ["v0.0.1"], "{file}");
    }
}

#[test]
fn a_package_starts_from_its_version_file() {
    let repo = repository(&cargo(&[]), "feat: add", &BOTH);
    remove_tags(repo.path(), &["a@1.0.0", "b@2.0.0"]);

    let plan = bump(repo.path(), &["--dry-run"]);
    assert!(plan.contains("1.0.0 \u{2192} 1.1.0 (minor"), "{plan}");
    bump(repo.path(), &[]);

    assert_eq!(tags(repo.path()), ["a@1.1.0", "b@2.1.0", "v3.1.0"]);
    let manifest = versions(repo.path(), "crates/b/Cargo.toml");
    assert_eq!(manifest, ["version = \"2.1.0\""]);
}

#[test]
fn a_dependent_package_starts_from_its_version_file() {
    let manifest = format!("{CARGO_B}\n[dependencies]\na = {{ workspace = true }}\n");
    let files = cargo(&[("crates/b/Cargo.toml", &manifest)]);
    let repo = repository(&files, "feat: add", &BOTH[..1]);
    remove_tags(repo.path(), &["b@2.0.0"]);
    bump(repo.path(), &[]);
    assert_eq!(tags(repo.path()), ["a@1.1.0", "b@2.0.1", "v3.1.0"]);
}

#[test]
fn a_package_starts_from_the_version_of_its_workspace() {
    let root = format!("{CARGO_ROOT}\n[workspace.package]\nversion = \"3.0.0\"\n");
    let b = CARGO_B.replace("version = \"2.0.0\"", "version.workspace = true");
    let files = cargo(&[("Cargo.toml", &root), ("crates/b/Cargo.toml", &b)]);
    let repo = repository(&files, "feat: add", &BOTH[1..]);
    remove_tags(repo.path(), &["b@2.0.0"]);
    bump(repo.path(), &[]);
    assert_eq!(tags(repo.path()), ["b@3.1.0", "v3.1.0"]);
}

/// The root bump writes the manifest of the package `top` too.
#[test]
fn a_package_in_the_root_does_not_start_from_another_package() {
    let config = "monorepo = true\n[[packages]]\nname = \"top\"\npath = \".\"\n\
        [[packages]]\nname = \"b\"\npath = \"crates/b\"\n";
    let root = "[package]\nname = \"top\"\nversion = \"3.0.0\"\nedition = \"2021\"\n\n\
        [workspace]\nmembers = [\"crates/b\"]\n";
    let b = CARGO_B.replace("2.0.0", "7.0.0");
    let files = [
        (".git-std.toml", config),
        ("Cargo.toml", root),
        ("src/lib.rs", ""),
        ("crates/b/Cargo.toml", b.as_str()),
        ("crates/b/src/lib.rs", ""),
    ];
    let repo = repository(&files, "feat: add", &["change"]);
    remove_tags(repo.path(), &["v3.0.0"]);
    bump(repo.path(), &[]);
    assert_eq!(tags(repo.path()), ["top@3.1.0", "v3.1.0"]);
}

/// The packages have their own versions, also in a directory with a custom
/// version file.
#[test]
fn the_root_does_not_start_from_the_version_of_a_package() {
    let b = CARGO_B.replace("2.0.0", "7.0.0");
    let nested = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"crates/a\"\n\
        [[packages]]\nname = \"b\"\npath = \"svc\"\n\
        [[packages.version_files]]\npath = \"rust/Cargo.toml\"\n\
        regex = 'version = \"([^\"]+)\"'\n";
    let members = CARGO_ROOT
        .replace("\"crates/*\"", "\"crates/*\", \"svc/rust\"")
        .replace("crates/b", "svc/rust");
    let default = cargo(&[("crates/b/Cargo.toml", &b)]);
    let custom = vec![
        (".git-std.toml", nested),
        ("Cargo.toml", members.as_str()),
        ("crates/a/Cargo.toml", CARGO_A),
        ("crates/a/src/lib.rs", ""),
        ("svc/rust/Cargo.toml", b.as_str()),
        ("svc/rust/src/lib.rs", ""),
    ];
    for files in [default, custom] {
        let repo = repository(&files, "feat: add", &["change"]);
        remove_tags(repo.path(), &["v3.0.0"]);
        bump(repo.path(), &[]);
        assert_eq!(tags(repo.path()), ["v0.0.1"]);
    }

    let root = format!("{CARGO_ROOT}\n[workspace.package]\nversion = \"4.0.0\"\n");
    let files = cargo(&[("Cargo.toml", &root), ("crates/b/Cargo.toml", &b)]);
    let repo = repository(&files, "feat: add", &["change"]);
    remove_tags(repo.path(), &["v3.0.0"]);
    bump(repo.path(), &[]);
    assert_eq!(tags(repo.path()), ["v4.1.0"]);
}
