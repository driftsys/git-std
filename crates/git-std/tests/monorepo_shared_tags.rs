//! Two releases that would get the same tag stop `git std bump` before it changes
//! anything.

mod version_file_support;

use std::path::Path;
use version_file_support::*;

const MONOREPO: (&str, &str) = (".git-std.toml", "monorepo = true\n");
const CODE: &str = "GITSTD-BUMP-PLAN";

fn listed(versioning: &str, packages: &[(&str, &str)]) -> String {
    let entries = packages
        .iter()
        .map(|(name, path)| format!("[[packages]]\nname = \"{name}\"\npath = \"{path}\"\n"));
    format!(
        "monorepo = true\n{versioning}{}",
        entries.collect::<String>()
    )
}

fn assert_other_forms_stop(repo: &Path, args: &[&str], message: &str) {
    let output = std_command(repo, &[&["bump"], args].concat());
    assert_eq!(output.status.code(), Some(2), "{args:?}: {output:?}");
    let error = with_slashes(&text(&output.stderr));
    assert!(error.contains(message), "{args:?}: {error}");
}

/// In some of the cases, only one of the two packages has a new commit.
#[test]
fn two_packages_with_one_name_stop_the_bump() {
    let web = "{\"name\": \"web\", \"version\": \"1.0.0\"}";
    let crate_web = "[package]\nname = \"web\"\nversion = \"1.0.0\"\n";
    let config = listed("", &[("web", "a"), ("web", "n")]);
    let cases = [
        (
            vec![
                MONOREPO,
                ("deno.json", "{\"workspace\": [\"apps/*/web\"]}"),
                ("apps/one/web/package.json", "{\"version\": \"1.0.0\"}"),
                ("apps/two/web/package.json", "{\"version\": \"1.0.0\"}"),
            ],
            "apps/one/web and apps/two/web",
        ),
        (
            vec![
                MONOREPO,
                ("package.json", "{\"workspaces\": [\"a\", \"n\"]}"),
                ("a/package.json", web),
                ("n/package.json", web),
            ],
            "a and n",
        ),
        (
            vec![
                MONOREPO,
                ("Cargo.toml", "[workspace]\nmembers = [\"a\", \"n\"]\n"),
                ("a/Cargo.toml", crate_web),
                ("n/Cargo.toml", crate_web),
            ],
            "a and n",
        ),
        (
            vec![
                MONOREPO,
                ("libs/web/VERSION", "1.0.0\n"),
                ("packages/web/VERSION", "1.0.0\n"),
            ],
            "packages/web and libs/web",
        ),
        (vec![(".git-std.toml", &*config)], "a and n"),
    ];
    let mut failures = Vec::new();
    for (files, paths) in cases {
        let message =
            format!("two packages have the name 'web': {paths} (give each package its own name)");
        let result = std::panic::catch_unwind(|| {
            let repo = repository(&files);
            assert_stops_with(repo.path(), paths, CODE, &message);
            assert_other_forms_stop(repo.path(), &["--package", "web"], &message);
            assert_other_forms_stop(repo.path(), &["--no-tag"], &message);
            assert_other_forms_stop(repo.path(), &["--stable", "--no-tag"], &message);
        });
        if result.is_err() {
            failures.push(paths);
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn two_packages_with_one_tag_stop_the_bump() {
    let versioning = "[versioning]\ntag_template = \"p{version}\"\n";
    let config = listed(versioning, &[("one", "a"), ("two", "n")]);
    let repo = repository(&[(".git-std.toml", &config)]);
    let message = "the packages 'one' (a) and 'two' (n) would have the same tags: \
                   tag_template \"p{version}\" needs {name}";
    assert_stops_with(repo.path(), "tag_template", CODE, message);
    assert_other_forms_stop(repo.path(), &["--no-tag"], message);
    assert_other_forms_stop(repo.path(), &["--stable", "--no-tag"], message);
}

#[test]
fn a_package_with_the_tag_of_the_root_stops_the_bump() {
    let versioning = "[versioning]\ntag_template = \"v{version}\"\n";
    let config = listed(versioning, &[("one", "a")]);
    let files = [(".git-std.toml", &*config), ("VERSION", "1.0.0\n")];
    let repo = repository(&files);
    let refs = git(repo.path(), &["for-each-ref"]);
    for args in [&["bump"][..], &["bump", "--dry-run"]] {
        let output = std_command(repo.path(), args);
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        let error = text(&output.stderr);
        let expected = "the root and the package 'one' would both get the tag 'v1.1.0'";
        assert!(error.contains(expected), "{error}");
        assert_eq!(git(repo.path(), &["for-each-ref"]), refs);
        assert_eq!(git(repo.path(), &["status", "--porcelain"]), "");
    }
    // Without tags, the bump is right.
    succeeds(repo.path(), &["bump", "--no-tag"]);
    let repo = repository(&files);
    succeeds(repo.path(), &["bump", "--no-commit"]);
}

/// The names and the versions are different, but the text of the tags is the same.
#[test]
fn two_packages_with_one_planned_tag_stop_the_bump() {
    let versioning = "[versioning]\ntag_template = \"{name}{version}\"\n";
    let config = listed(versioning, &[("a", "a"), ("a1", "m")]);
    let files = [
        (".git-std.toml", &*config),
        ("a/VERSION", "11.0.0\n"),
        ("m/VERSION", "1.0.0\n"),
    ];
    let repo = repository(&files);
    let refs = git(repo.path(), &["for-each-ref"]);
    let output = std_command(repo.path(), &["bump"]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let error = text(&output.stderr);
    let expected = "the package 'a' and the package 'a1' would both get the tag 'a11.1.0'";
    assert!(error.contains(expected), "{error}");
    assert_eq!(git(repo.path(), &["for-each-ref"]), refs);
    assert_eq!(git(repo.path(), &["status", "--porcelain"]), "");
}

/// The hook runs after the first check.
#[test]
fn a_pre_bump_hook_that_gives_two_packages_one_name_stops_the_bump() {
    let one = "{\"name\": \"one\", \"version\": \"1.0.0\"}";
    let two = "{\"name\": \"two\", \"version\": \"1.0.0\"}";
    let repo = repository_without_tag_of_a(&[
        MONOREPO,
        ("deno.json", "{\"workspace\": [\"a\", \"n\"]}"),
        ("a/deno.json", one),
        ("n/deno.json", two),
        (".githooks/pre-bump.hooks", "! cp a/deno.json n/deno.json\n"),
    ]);
    let refs = git(repo.path(), &["for-each-ref"]);
    let output = std_command(repo.path(), &["bump"]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let error = text(&output.stderr);
    assert!(
        error.contains("two packages have the name 'one'"),
        "{error}"
    );
    assert_eq!(git(repo.path(), &["for-each-ref"]), refs);
    assert!(!repo.path().join("a/CHANGELOG.md").exists());
}

#[test]
fn a_package_that_is_listed_twice_is_released_once() {
    let config = listed("", &[("a", "a"), ("a", "./a/")]);
    let repo = repository(&[(".git-std.toml", &config), ("a/VERSION", "1.0.0\n")]);
    succeeds(repo.path(), &["bump"]);
    let tags = git(repo.path(), &["tag", "--points-at", "HEAD"]);
    assert_eq!(tags, "a@1.1.0\nv1.1.0\n");
    let subject = git(repo.path(), &["log", "-1", "--format=%s"]);
    assert_eq!(subject, "chore(release): v1.1.0, a@1.1.0\n");
}

/// The tags of the root do not have its name.
#[test]
fn a_member_with_the_name_of_the_root_is_released() {
    let named = |rest: &str| format!("{{\"name\": \"a\", \"version\": \"1.0.0\"{rest}}}");
    let root = named(", \"workspace\": [\".\", \"a\"]");
    let member = named("");
    let repo = repository(&[MONOREPO, ("deno.json", &root), ("a/deno.json", &member)]);
    succeeds(repo.path(), &["bump"]);
    let tags = git(repo.path(), &["tag", "--points-at", "HEAD"]);
    assert_eq!(tags, "a@1.1.0\nv1.1.0\n");
}
