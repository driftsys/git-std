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
    let message = "the package 'one' (a) and the root would have the same tags: \
                   both tag prefixes are 'v' (change versioning.tag_template or \
                   versioning.tag_prefix)";
    assert_stops_with(repo.path(), "root", CODE, message);
    let output = std_command(repo.path(), &["bump", "--format", "json"]);
    assert!(output.stderr.is_empty());
    let doc: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(doc["exit_code"], 2);
    assert_eq!(doc["diagnostics"].as_array().unwrap().len(), 1);
    for args in [
        &["--no-tag"][..],
        &["--no-commit"],
        &["--stable", "--no-tag"],
        &["--package", "one"],
    ] {
        assert_other_forms_stop(repo.path(), args, message);
    }
}

/// The longer prefix can be read as part of a version.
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
    let expected = "the tags of the package 'a1' (m) would also count as releases of \
                    the package 'a' (a): the tag prefix 'a1' is the tag prefix 'a' \
                    followed by the start of a version (change versioning.tag_template \
                    or versioning.tag_prefix)";
    assert!(error.contains(expected), "{error}");
    assert_other_forms_stop(repo.path(), &["--no-tag"], expected);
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
    let output = succeeds(repo.path(), &["bump", "--dry-run", "--format", "json"]);
    let doc: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(doc["root_previous_version"], "1.0.0");
    assert_eq!(doc["packages"][0]["previous_version"], "1.0.0");
    succeeds(repo.path(), &["bump"]);
    let tags = git(repo.path(), &["tag", "--points-at", "HEAD"]);
    assert_eq!(tags, "a@1.1.0\nv1.1.0\n");
}

#[test]
fn root_prefix_overlap() {
    let config = listed(
        "[versioning]\ntag_template='{name}{version}'\n",
        &[("v2", "a")],
    );
    let repo = repository(&[(".git-std.toml", &config)]);
    assert_stops_with(
        repo.path(),
        "root",
        CODE,
        "the tags of the package 'v2' (a) would also count as releases of the root: \
         the tag prefix 'v2' is the tag prefix 'v' followed by the start of a version \
         (change versioning.tag_template or versioning.tag_prefix)",
    );
}

fn distinct_prefixes_plan(template: &str, other: &str) {
    let config = listed(
        &format!("[versioning]\ntag_template='{template}'\n"),
        &[("core", "a"), (other, "m")],
    );
    let repo = repository(&[(".git-std.toml", &config)]);
    for (name, version) in [("core", "1.0.0"), (other, "5.0.0")] {
        let tag = template
            .replace("{name}", name)
            .replace("{version}", version);
        git(repo.path(), &["tag", &tag, "HEAD~"]);
    }
    let output = succeeds(repo.path(), &["bump", "--dry-run", "--format", "json"]);
    let doc: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(doc["root_previous_version"], "1.0.0");
    assert_eq!(doc["packages"][0]["previous_version"], "1.0.0");
    assert_eq!(doc["packages"][1]["previous_version"], "5.0.0");
}

#[test]
fn at_separator_plan() {
    distinct_prefixes_plan("{name}@{version}", "core2");
}

#[test]
fn hyphen_separator_plan() {
    distinct_prefixes_plan("{name}-{version}", "core2");
}

#[test]
fn directory_separator_plan() {
    distinct_prefixes_plan("{name}/v{version}", "core2");
}

#[test]
fn letter_separator_plan() {
    distinct_prefixes_plan("{name}v{version}", "core2");
}

#[test]
fn nonnumeric_suffix_plan() {
    distinct_prefixes_plan("{name}{version}", "core-utils");
}

#[test]
fn hook_introduces_prefix_overlap() {
    let repo = repository_without_tag_of_a(&[
        (
            ".git-std.toml",
            "monorepo=true\n[versioning]\ntag_template='{name}{version}'",
        ),
        ("deno.json", r#"{"workspace":["a","m"]}"#),
        ("a/deno.json", r#"{"name":"core","version":"1.0.0"}"#),
        ("m/deno.json", r#"{"name":"other","version":"1.0.0"}"#),
        (
            ".githooks/pre-bump.hooks",
            "! sed 's/other/core2/' m/deno.json > m/new && mv m/new m/deno.json\n",
        ),
    ]);
    let refs = git(repo.path(), &["for-each-ref"]);
    assert_other_forms_stop(
        repo.path(),
        &[],
        "the tags of the package 'core2' (m) would also count as releases of the package 'core' (a)",
    );
    assert_eq!(git(repo.path(), &["for-each-ref"]), refs);
    assert!(!repo.path().join("a/CHANGELOG.md").exists());
    assert_eq!(
        git(repo.path(), &["status", "--porcelain"]),
        " M m/deno.json\n"
    );
    assert_eq!(
        std::fs::read_to_string(repo.path().join("a/deno.json")).unwrap(),
        r#"{"name":"core","version":"1.0.0"}"#
    );
}
