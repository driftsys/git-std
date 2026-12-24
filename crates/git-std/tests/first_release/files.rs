//! The files that give the version of a first release.

use super::monorepo_support::{bump, git, repository};

/// The root and the package `a`.
const MONOREPO: &str = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"a\"\n";
const GLOB: &str = "version_files]]\npath = \"conf/*.txt\"\nregex = 'v=(\\S+)'\n";

/// A repository without tags and with a `feat` commit in the root and in `a`.
fn untagged(config: &str, files: &[(&str, &str)]) -> tempfile::TempDir {
    let files = [&[(".git-std.toml", config)], files].concat();
    let repo = repository(&files, "feat: add", &["change", "a/change"]);
    let tags = ["tag", "--delete", "v3.0.0", "a@1.0.0", "b@2.0.0"];
    git(repo.path(), &tags);
    repo
}

/// The tags after a bump in `directory`.
fn released(config: &str, files: &[(&str, &str)], directory: &str, args: &[&str]) -> Vec<String> {
    let repo = untagged(config, files);
    bump(&repo.path().join(directory), args);
    let tags = git(repo.path(), &["tag", "--points-at", "HEAD"]);
    tags.lines().map(String::from).collect()
}

#[test]
fn the_highest_version_counts_in_each_order() {
    let config = format!("[[{GLOB}");
    for (version, custom, tag) in [
        ("3.0.0", "v=1.0.0", "v3.1.0"),
        ("1.0.0", "v=3.0.0", "v3.1.0"),
        ("9.0.0", "v=10.0.0", "v10.1.0"),
        ("10.0.0", "v=9.0.0", "v10.1.0"),
    ] {
        let files = [("VERSION", version), ("conf/app.txt", custom)];
        assert_eq!(released(&config, &files, "", &[]), [tag], "{files:?}");
    }
}

#[test]
fn a_prerelease_in_the_file_counts() {
    let files = [("VERSION", "3.0.0-rc.1\n")];
    let first = released("", &files, "", &["--first-release"]);
    assert_eq!(first, ["v3.0.0-rc.1"]);
    assert_eq!(released("", &files, "", &[]), ["v3.1.0"]);
}

#[test]
fn a_subdirectory_gives_the_same_version() {
    let files = [("VERSION", "3.0.0\n")];
    assert_eq!(released("", &files, "a", &[]), ["v3.1.0"]);
    assert_eq!(released("", &files, "a", &["--stable"]), ["v4.0.0"]);
}

/// The counter of a calver version starts at 0 without a release tag.
#[test]
fn a_calver_version_in_the_files_does_not_count() {
    for config in [
        "scheme = \"calver\"\n",
        &format!("scheme = \"calver\"\n{MONOREPO}"),
    ] {
        let expected = released(config, &[], "", &[]);
        let version = expected.last().unwrap().trim_start_matches('v');
        let in_file = format!("{}.7\n", version.strip_suffix(".0").unwrap());
        let files = [("VERSION", in_file.as_str()), ("a/VERSION", &in_file)];
        assert_eq!(released(config, &files, "", &[]), expected);
    }
}

#[test]
fn the_root_and_a_package_start_from_their_own_files() {
    let patch = format!("scheme = \"patch\"\n{MONOREPO}");
    let versions = [("VERSION", "3.0.0\n"), ("a/VERSION", "5.0.0\n")];
    let json =
        |version: &str| format!("{{\n  \"name\": \"x\",\n  \"version\": \"{version}\"\n}}\n");
    let (root, package) = (json("3.0.0"), json("5.0.0"));
    let npm = [
        ("package.json", root.as_str()),
        ("a/package.json", &package),
    ];
    let deno = [("deno.json", root.as_str()), ("a/deno.json", &package)];
    for (config, files, tags) in [
        (MONOREPO, versions, ["a@5.1.0", "v3.1.0"]),
        (&patch, versions, ["a@5.0.1", "v3.0.1"]),
        (MONOREPO, npm, ["a@5.1.0", "v3.1.0"]),
        (MONOREPO, deno, ["a@5.1.0", "v3.1.0"]),
    ] {
        assert_eq!(released(config, &files, "", &[]), tags, "{files:?}");
    }

    let named = released(MONOREPO, &versions, "", &["--package", "a"]);
    assert!(named.contains(&"a@5.1.0".to_string()), "{named:?}");
}

#[test]
fn custom_version_files_count_in_a_monorepo() {
    let globs = format!(
        "monorepo = true\n[[{GLOB}{}[[packages.{GLOB}",
        &MONOREPO[16..]
    );
    let files = [("conf/x.txt", "v=3.0.0"), ("a/conf/x.txt", "v=5.0.0")];
    assert_eq!(released(&globs, &files, "", &[]), ["a@5.1.0", "v3.1.0"]);

    // The root can list a file of a package.
    let listed = "[[version_files]]\npath = \"a/VERSION\"\nregex = '(\\S+)'\n";
    let config = format!("monorepo = true\n{listed}{}", &MONOREPO[16..]);
    let files = [("VERSION", "3.0.0\n"), ("a/VERSION", "5.0.0\n")];
    assert_eq!(released(&config, &files, "", &[]), ["a@5.1.0", "v5.1.0"]);
}

/// The bump writes the version of a crate in a subdirectory that is not a
/// package.
#[test]
fn a_crate_that_is_not_a_package_counts() {
    let member = "[package]\nname = \"b\"\nversion = \"7.0.0\"\nedition = \"2021\"\n";
    let workspace = "[workspace]\nresolver = \"2\"\nmembers = [\"b\"]\n";
    let root = [
        ("Cargo.toml", workspace),
        ("b/Cargo.toml", member),
        ("b/src/lib.rs", ""),
    ];
    assert_eq!(released(MONOREPO, &root, "", &[]), ["a@0.1.0", "v7.1.0"]);

    let package = [
        ("VERSION", "3.0.0\n"),
        ("a/Cargo.toml", workspace),
        ("a/b/Cargo.toml", member),
        ("a/b/src/lib.rs", ""),
    ];
    assert_eq!(released(MONOREPO, &package, "", &[]), ["a@7.1.0", "v3.1.0"]);
}
