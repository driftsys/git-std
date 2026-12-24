//! A package that names a Cargo manifest in `[[packages.version_files]]`.

mod monorepo_support;

use monorepo_support::{BOTH, CARGO_A, CARGO_B, bump, cargo, git, repository, versions};

const VERSION_LINE: &str = "version = \"([^\"]+)\"";

const ROOT: &str = "[workspace]\nmembers = [\"svc/a/rust\", \"crates/b\"]\nresolver = \"2\"\n\n\
    [workspace.dependencies]\n\
    a = { path = \"svc/a/rust\", version = \"1.0.0\" }\n\
    b = { path = \"crates/b\", version = \"2.0.0\" }\n";

/// A workspace in which the package `a` in `svc/a` writes its version into
/// `a.txt`, and into `file` with `regex`. The crate `a` is in `svc/a/rust`. The crate `b` is not
/// a package.
fn workspace(file: &str, regex: &str, crate_b: &str, changed: &[&str]) -> tempfile::TempDir {
    let config = format!(
        "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"svc/a\"\n\
         [[packages.version_files]]\npath = \"a.txt\"\nregex = 'a (.*)'\n\
         [[packages.version_files]]\npath = \"{file}\"\nregex = '{regex}'\n"
    );
    let mut files = cargo(&[
        (".git-std.toml", &config),
        ("Cargo.toml", ROOT),
        ("svc/a/a.txt", "a 1.0.0\n"),
        ("svc/a/rust/Cargo.toml", CARGO_A),
        ("svc/a/rust/src/lib.rs", ""),
        ("crates/b/Cargo.toml", crate_b),
    ]);
    files.retain(|(name, _)| !name.starts_with("crates/a/"));
    repository(&files, "feat: add", changed)
}

#[test]
fn the_root_version_does_not_replace_the_version_of_the_package() {
    let repo = workspace("rust/Cargo.toml", VERSION_LINE, CARGO_B, &["svc/a/change"]);
    let path = repo.path();

    bump(path, &[]);

    let tags = git(path, &["tag", "--points-at", "HEAD"]);
    assert_eq!(tags, "a@1.1.0\nv3.1.0\n");
    assert_eq!(
        versions(path, "svc/a/rust/Cargo.toml"),
        ["version = \"1.1.0\""]
    );
    assert_eq!(
        versions(path, "crates/b/Cargo.toml"),
        ["version = \"3.1.0\""]
    );
    assert_eq!(
        versions(path, "Cargo.toml"),
        [
            "a = { path = \"svc/a/rust\", version = \"1.1.0\" }",
            "b = { path = \"crates/b\", version = \"3.1.0\" }"
        ]
    );
    let locked = versions(path, "Cargo.lock");
    assert_eq!(locked, ["version = \"1.1.0\"", "version = \"3.1.0\""]);
}

#[test]
fn a_package_without_a_new_version_keeps_the_version_in_its_manifest() {
    let repo = workspace("*/Cargo.toml", VERSION_LINE, CARGO_B, &BOTH);
    let path = repo.path();

    bump(path, &[]);

    let tags = git(path, &["tag", "--points-at", "HEAD"]);
    assert_eq!(tags, "v3.1.0\n");
    assert_eq!(
        versions(path, "svc/a/rust/Cargo.toml"),
        ["version = \"1.0.0\""]
    );
    assert_eq!(
        versions(path, "Cargo.toml")[0],
        "a = { path = \"svc/a/rust\", version = \"1.0.0\" }"
    );
}

/// The pattern can leave a part of the version as it is.
#[test]
fn a_pattern_can_match_a_part_of_the_version() {
    for (version, regex, expected) in [
        ("1.0.0-dev", "version = \"([0-9.]+)-dev\"", "1.1.0-dev"),
        ("1.0.0+rust", "version = \"([0-9.]+)", "1.1.0+rust"),
    ] {
        let repo = workspace("*/Cargo.toml", regex, CARGO_B, &["svc/a/change"]);
        let path = repo.path();
        let manifest = path.join("svc/a/rust/Cargo.toml");
        std::fs::write(manifest, CARGO_A.replace("1.0.0", version)).unwrap();
        git(path, &["commit", "--all", "--quiet", "-m", "fix: version"]);

        bump(path, &[]);

        let expected = format!("version = \"{expected}\"");
        assert_eq!(versions(path, "svc/a/rust/Cargo.toml"), [expected]);
    }
}

/// The package writes a dependency here, not the version of the crate `b`.
#[test]
fn a_manifest_in_which_the_package_writes_another_version_follows_the_root() {
    // The versions are equal, but only one of them is the one of the crate.
    let crate_b = CARGO_B.replace("2.0.0", "1.0.0");
    let crate_b = format!("{crate_b}[package.metadata]\nuses-a-version = \"1.0.0\"\n");
    let file = "../../crates/b/Cargo.toml";
    let regex = "uses-a-version = \"([^\"]+)\"";
    let repo = workspace(file, regex, &crate_b, &["svc/a/change"]);
    let path = repo.path();

    bump(path, &[]);

    assert_eq!(
        versions(path, "crates/b/Cargo.toml"),
        ["version = \"3.1.0\"", "uses-a-version = \"1.1.0\""]
    );
}

/// The release can be tagged later, so `git std tag` must accept its files.
#[test]
fn the_release_can_be_tagged_later() {
    let repo = workspace("rust/Cargo.toml", VERSION_LINE, CARGO_B, &["svc/a/change"]);
    let path = repo.path();

    bump(path, &["--no-tag"]);
    let output = assert_cmd::Command::cargo_bin("git-std")
        .unwrap()
        .args(["tag", "HEAD"])
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .current_dir(path)
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let tags = git(path, &["tag", "--points-at", "HEAD"]);
    assert_eq!(tags, "a@1.1.0\nv3.1.0\n");
}

#[test]
fn the_manifest_can_be_outside_the_package() {
    let file = "../a/rust/Cargo.toml";
    let repo = workspace(file, VERSION_LINE, CARGO_B, &["svc/a/change"]);

    bump(repo.path(), &[]);

    let manifest = versions(repo.path(), "svc/a/rust/Cargo.toml");
    assert_eq!(manifest, ["version = \"1.1.0\""]);
}

/// The package writes a template next to the manifest of the crate `b`.
#[test]
fn a_file_with_another_name_does_not_change_which_version_a_crate_gets() {
    let file = "../../crates/b/Cargo.toml.in";
    let repo = workspace(file, VERSION_LINE, CARGO_B, &["svc/a/change"]);
    let path = repo.path();
    std::fs::write(path.join("crates/b/Cargo.toml.in"), CARGO_A).unwrap();
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", "chore: add a template"]);

    bump(path, &[]);

    let manifest = versions(path, "crates/b/Cargo.toml");
    assert_eq!(manifest, ["version = \"3.1.0\""]);
    let template = versions(path, "crates/b/Cargo.toml.in");
    assert_eq!(template, ["version = \"1.1.0\""]);
}

#[test]
fn a_glob_gives_a_warning_only_for_a_new_version() {
    for (file, warning) in [
        (
            "none/*.toml",
            "no files matched version_files glob: none/*.toml",
        ),
        (
            "none/[/x.toml",
            "invalid version_files glob pattern: none/[/x.toml",
        ),
    ] {
        for (changed, is_expected) in [(&["svc/a/change"][..], true), (&BOTH, false)] {
            let repo = workspace(file, VERSION_LINE, CARGO_B, changed);
            let printed = bump(repo.path(), &[]);
            assert_eq!(printed.contains(warning), is_expected, "{printed}");
        }
    }
}
