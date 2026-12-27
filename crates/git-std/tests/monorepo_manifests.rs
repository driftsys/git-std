//! The manifests from which `git std bump` takes the packages of a monorepo: the ones
//! that it can read, and the ones that stop it.

mod version_file_support;

use std::path::Path;
use version_file_support::*;

const MONOREPO: (&str, &str) = (".git-std.toml", "monorepo = true\n");

/// Bump, and give the tags of the release. `a` has a new commit, and `n` needs `a`.
fn released_tags(files: &[(&str, &str)]) -> Vec<String> {
    let repo = repository(files);
    let path = repo.path();
    for tag in ["@s/a@1.0.0", "@s/n@1.0.0"] {
        git(path, &["tag", tag, "v1.0.0"]);
    }
    succeeds(path, &["bump"]);
    let tags = git(path, &["tag", "--points-at", "HEAD"]);
    tags.lines().map(String::from).collect()
}

/// The names of the packages that a bump would release.
fn planned_names(repo: &Path) -> Vec<String> {
    let output = succeeds(repo, &["bump", "--dry-run", "--format", "json"]);
    let plan: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let packages = plan["packages"].as_array().unwrap().iter();
    let names = packages.map(|package| package["name"].as_str().unwrap().to_string());
    names.collect()
}

#[test]
fn a_deno_manifest_can_have_all_that_the_bump_accepts() {
    let expected = ["@s/a@1.1.0", "@s/n@1.0.1", "v1.1.0"];
    for (before, after) in [
        ("{", "}"),
        ("// c\n{", "}"),
        ("{ /* c */ ", ",}"),
        ("\u{feff}{", "}"),
        ("{'x': 0xff y: 1e999, 'z': ['\\x41'], ", "}"),
    ] {
        for name in ["deno.json", "deno.jsonc"] {
            let manifest = |fields: &str| format!("{before}{fields}{after}");
            let root = manifest(r#""version": "1.0.0", "workspace": ["a", "n"]"#);
            let a = manifest(r#""name": "@s/a", "version": "1.0.0""#);
            let n = r#""name": "@s/n", "version": "1.0.0", "imports": {"@s/a": "jsr:@s/a"}"#;
            let n = manifest(n);
            let files = [
                MONOREPO,
                (name, &*root),
                (&*format!("a/{name}"), &*a),
                (&*format!("n/{name}"), &*n),
            ];
            assert_eq!(released_tags(&files), expected, "{name}: {root}");
        }
    }
}

/// `vendor` in the root manifest has an effect on the members.
#[test]
fn a_deno_manifest_with_a_comment_keeps_its_vendor_setting() {
    let root = "// c\n{\"vendor\": true, \"workspace\": [\"**\"]}";
    let files = [
        MONOREPO,
        ("deno.json", root),
        (
            "a/deno.json",
            "{\"name\": \"@s/a\", \"version\": \"1.0.0\"}",
        ),
        (
            "vendor/x/deno.json",
            "{\"name\": \"x\", \"version\": \"1.0.0\"}",
        ),
    ];
    let repo = repository_without_tag_of_a(&files);
    assert_eq!(planned_names(repo.path()), ["@s/a"]);
}

/// A byte order mark hides no npm package.
#[test]
fn a_package_json_can_start_with_a_byte_order_mark() {
    let mark = "\u{feff}";
    for (root_mark, member_mark) in [("", ""), (mark, ""), ("", mark), (mark, mark)] {
        let root = format!("{root_mark}{{\"workspaces\": [\"a\", \"n\"]}}");
        let a = format!("{member_mark}{{\"name\": \"@s/a\", \"version\": \"1.0.0\"}}");
        let n = format!(
            "{member_mark}{{\"name\": \"@s/n\", \"version\": \"1.0.0\", \
             \"dependencies\": {{\"@s/a\": \"1\"}}}}"
        );
        let files = [
            MONOREPO,
            ("package.json", &*root),
            ("a/package.json", &*a),
            ("n/package.json", &*n),
            // npm can create these, if it is there.
            (".gitignore", "node_modules\npackage-lock.json\n"),
        ];
        let repo = repository_without_tag_of_a(&files);
        let path = repo.path();
        assert_eq!(planned_names(path), ["@s/a", "@s/n"]);
        for tag in ["@s/a@1.0.0", "@s/n@1.0.0"] {
            git(path, &["tag", tag, "v1.0.0"]);
        }
        for (version, needed) in [("1.1.0", "1.0.1"), ("1.2.0", "1.0.2")] {
            let tags = format!("@s/a@{version}\n@s/n@{needed}\nv{version}\n");
            for args in [&["bump"][..], &["tag", "HEAD"]] {
                succeeds(path, args);
                assert_eq!(git(path, &["tag", "--points-at", "HEAD"]), tags, "{args:?}");
            }
            let manifest = released(path, "a/package.json");
            // npm changes the other text and removes the mark.
            let manifest = manifest.strip_prefix(mark).unwrap_or(&manifest);
            let manifest: serde_json::Value = serde_json::from_str(manifest).unwrap();
            assert_eq!(manifest["version"], version);
            std::fs::write(path.join("a/change"), version).unwrap();
            git(path, &["commit", "--quiet", "-am", "feat: change"]);
        }
    }
}

/// npm accepts these files, and the bump writes them.
#[test]
fn a_package_json_can_have_a_value_that_serde_json_cannot_convert() {
    let deep = format!("{}{}", "[".repeat(200), "]".repeat(200));
    for value in ["\"\\ud800\"", "1e999", &deep] {
        let root = format!("{{\"x\": {value}, \"workspaces\": [\"a\"]}}");
        let a = format!("{{\"x\": {value}, \"name\": \"@s/a\", \"version\": \"1.0.0\"}}");
        let files = [MONOREPO, ("package.json", &*root), ("a/package.json", &*a)];
        assert_eq!(released_tags(&files), ["@s/a@1.1.0", "v1.1.0"], "{value}");
    }
}

/// The names or the members are not known, so the bump would release other packages.
/// The new commit does not change `n`.
#[test]
fn a_manifest_that_is_not_valid_stops_the_bump() {
    let deno = ("deno.json", "{\"workspace\": [\"a\", \"n\"]}");
    let npm = ("package.json", "{\"workspaces\": [\"a\", \"n\"]}");
    let broken = "{\"name\": \"@s/n\", \"version\": \"1.0.0\"";
    let a = ("a/VERSION", "1.0.0\n");
    let cases = [
        (vec![a, ("deno.json", "{\"workspace\": [\"a\"]")], "JSON"),
        (vec![a, ("deno.jsonc", "{\"workspace\": [\"a\"]")], "JSON"),
        (
            vec![a, ("package.json", "{\"workspaces\": [\"a\"],}")],
            "JSON",
        ),
        (
            vec![a, ("Cargo.toml", "[workspace]\nmembers = [\"a\"\n")],
            "TOML",
        ),
        (vec![a, ("package.json", "{// c\n}")], "JSON"),
        (vec![deno, a, ("n/deno.json", broken)], "JSON"),
        (vec![deno, a, ("n/deno.jsonc", broken)], "JSON"),
        (vec![npm, ("n/package.json", broken)], "JSON"),
    ];
    for (mut files, format) in cases {
        files.push(MONOREPO);
        let file = files[files.len() - 2].0;
        let repo = repository(&files);
        let mut message = format!("cannot read {file}: it is not a valid {format} file");
        if file == "package.json" {
            message += ": remove comments, trailing commas and other extensions of JSON, also if \
                        the package manager accepts them";
        }
        assert_stops_with(repo.path(), file, "GITSTD-IO-READ", &message);
    }
}

/// The files of an npm workspace with the member `packages/a` and a manifest in
/// `directory` that is not valid, such as a template.
fn npm(entries: &str, directory: &str) -> tempfile::TempDir {
    let root = format!("{{\"workspaces\": {entries}}}");
    repository_without_tag_of_a(&[
        MONOREPO,
        ("package.json", &root),
        (
            "packages/a/package.json",
            "{\"name\": \"@s/a\", \"version\": \"1.0.0\"}",
        ),
        (&format!("{directory}/package.json"), "{\"name\": {{name}}}"),
    ])
}

/// Except for the last two, npm does not read these files: `npm pkg get name --workspaces`
/// lists only `@s/a`.
#[test]
fn an_invalid_manifest_that_npm_ignores_does_not_stop_the_bump() {
    let mut failures = Vec::new();
    for (entries, directory) in [
        (r#"["packages/*"]"#, "packages/.template"),
        (r#"["packages/**"]"#, "packages/a/.cache/x"),
        (
            r#"["packages/*", "!packages/template"]"#,
            "packages/template",
        ),
        (
            r#"["!packages/template", "packages/*"]"#,
            "packages/template",
        ),
        (
            r#"["packages/*", "!./packages/template/"]"#,
            "packages/template",
        ),
        (
            r#"["packages/*", "!packages/template/**"]"#,
            "packages/template",
        ),
        (
            r#"["packages/*", "!packages/{template,b}"]"#,
            "packages/template",
        ),
        (r#"["packages/**", "!**/test/**"]"#, "packages/a/test/x"),
        (
            r#"["packages/.tools/*", "packages/a", "!**/x"]"#,
            "packages/.tools/x",
        ),
        (r#"["packages/*", "!packages/[^a]*e"]"#, "packages/template"),
        (
            r#"["packages/**"]"#,
            "packages/a/node_modules/dep/test/broken",
        ),
        (
            r#"["packages/*", "packages/*/*/*"]"#,
            "packages/a/node_modules/dep",
        ),
        (
            r#"["packages/a", "packages/a/node_modules/dep"]"#,
            "packages/a/node_modules/dep",
        ),
        // yarn 4 excludes these.
        (
            r#"["packages/*", "!packages/n", "packages/n"]"#,
            "packages/n",
        ),
        (r#"["packages/**", "!packages/t"]"#, "packages/t/x"),
    ] {
        let repo = npm(entries, directory);
        let output = std_command(repo.path(), &["bump", "--dry-run", "--format", "json"]);
        let plan: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let packages = plan["packages"].as_array().into_iter().flatten();
        let names: Vec<_> = packages.map(|package| &package["name"]).collect();
        if names != ["@s/a"] {
            failures.push(format!("{entries} {directory}: {}", plan["diagnostics"]));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// npm fails for these files too.
#[test]
fn an_invalid_manifest_of_an_npm_member_stops_the_bump() {
    for (entries, directory) in [
        (r#"["./packages/*/"]"#, "packages/n"),
        (r#"["packages/**"]"#, "packages/n/x"),
        (r#"["packages/*", "!packages/x"]"#, "packages/n"),
        (r#"["packages/*", "!apps/a**"]"#, "packages/n"),
        (r#"["packages/a", "packages/.hidden"]"#, "packages/.hidden"),
        (r#"["packages/*", "packages/.hidden"]"#, "packages/.hidden"),
        (r#"["packages/a", "packages/.*"]"#, "packages/.hidden"),
        (r#"["packages/a", ".hidden/*"]"#, ".hidden/x"),
    ] {
        let file = format!("{directory}/package.json");
        let message = format!("cannot read {file}: it is not a valid JSON file");
        let repo = npm(entries, directory);
        assert_stops_with(repo.path(), &file, "GITSTD-IO-READ", &message);
    }
}

#[test]
fn a_member_name_that_is_not_utf8_stops_the_bump() {
    for (root, members, file) in [
        ("deno.json", "workspace", "n/deno.json"),
        ("package.json", "workspaces", "n/package.json"),
    ] {
        let manifest = format!("{{\"{members}\": [\"a\", \"n\"]}}");
        let repo = repository(&[MONOREPO, (root, &manifest), ("a/VERSION", "1.0.0\n")]);
        let path = repo.path();
        std::fs::write(path.join(file), b"{\"name\": \"\xe9\"}").unwrap();
        git(path, &["add", "."]);
        git(path, &["commit", "--quiet", "-m", "feat: add"]);
        let message = format!("cannot read {file}: stream did not contain valid UTF-8");
        assert_stops_with(path, file, "GITSTD-IO-READ", &message);
    }
}

/// These manifests do not decide the packages.
#[test]
fn another_manifest_that_is_not_valid_does_not_stop_the_bump() {
    let member = (
        "a/package.json",
        "{\"name\": \"a\", \"version\": \"1.0.0\"}",
    );
    let listed = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"a\"\n";
    let listed = (".git-std.toml", listed);
    let broken = ("n/deno.json", "{");
    let npm = |workspaces| ("package.json", workspaces);
    let deno = ("deno.json", "{\"workspace\": [\"a\", \"n\"]}");
    let unsupported = "{\"workspaces\": [\"a\", \"!@(b|c)\"]}";
    let excluded = "{\"workspaces\": [\"packages/*\", \"!packages/a\"]}";
    let package = ("packages/a/package.json", member.1);
    for files in [
        vec![listed, member, deno, broken],
        vec![listed, member, npm(unsupported)],
        vec![listed, member, npm(excluded), package],
        vec![MONOREPO, npm("{\"workspaces\": [\"a\"]}"), member, broken],
    ] {
        let repo = repository(&files);
        succeeds(repo.path(), &["bump"]);
        let tags = git(repo.path(), &["tag", "--points-at", "HEAD"]);
        assert_eq!(tags, "a@1.1.0\nv1.1.0\n", "{files:?}");
    }
}

/// The discovery uses the manifest, although the release does not contain it.
#[test]
fn a_manifest_that_git_ignores_and_that_is_not_valid_stops_the_bump() {
    for (root, file) in [
        ("{\"workspaces\": [\"a\"]}", "a/package.json"),
        ("{\"workspaces\": [\"a\"]", "package.json"),
    ] {
        let mut files = vec![(".gitignore", file), MONOREPO, ("package.json", root)];
        files.extend([("a/VERSION", "1.0.0\n"), ("a/package.json", "{")]);
        let repo = repository(&files);
        assert_eq!(git(repo.path(), &["ls-files", file]), "", "{file}");
        let message = format!("cannot read {file}: it is not a valid JSON file");
        assert_stops_with(repo.path(), file, "GITSTD-IO-READ", &message);
    }
}

/// This manifest does not decide the name, but the bump writes the version in it.
#[test]
fn an_invalid_package_json_of_a_deno_member_stops_the_bump_that_writes_it() {
    let root = ("deno.json", "{\"workspace\": [\"a\", \"n\"]}");
    let version = ("a/VERSION", "1.0.0\n");
    let repo = repository(&[MONOREPO, root, version, ("n/package.json", "{")]);
    git(repo.path(), &["tag", "n@1.0.0", "v1.0.0"]);
    succeeds(repo.path(), &["bump"]);
    let repo = repository(&[MONOREPO, root, ("a/package.json", "{")]);
    assert_stops_without_stable(repo.path(), "a/package.json");
}

/// The package would lose its name between the plan and the first change.
#[test]
fn a_manifest_that_a_pre_bump_hook_makes_invalid_stops_the_bump() {
    let files = [
        MONOREPO,
        ("deno.json", "{\"workspace\": [\"a\"]}"),
        (
            "a/deno.json",
            "{\"name\": \"@s/a\", \"version\": \"1.0.0\"}",
        ),
        (".githooks/pre-bump.hooks", "! echo { > a/deno.json\n"),
    ];
    let repo = repository_without_tag_of_a(&files);
    let refs = git(repo.path(), &["for-each-ref"]);
    let output = std_command(repo.path(), &["bump"]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let error = text(&output.stderr);
    let expected = "cannot read a/deno.json: it is not a valid JSON file";
    assert!(error.contains(expected), "{error}");
    assert_eq!(git(repo.path(), &["for-each-ref"]), refs);
}

/// Cargo comes before npm, and npm before Deno.
#[test]
fn the_first_manifest_with_members_decides() {
    let cargo = ("Cargo.toml", "[workspace]\nmembers = [\"a\"]\n");
    let crate_a = (
        "a/Cargo.toml",
        "[package]\nname = \"crate-a\"\nversion = \"1.0.0\"\n",
    );
    let npm = ("package.json", "{\"workspaces\": [\"m\"]}");
    let member = ("m/package.json", "{\"name\": \"npm-m\"}");
    let deno = ("deno.json", "{\"workspace\": [\"n\"]}");
    let member_n = ("n/deno.json", "{\"name\": \"deno-n\"}");
    let all = [cargo, crate_a, npm, member, deno, member_n];
    for (first, expected) in [(0, "crate-a"), (2, "npm-m"), (4, "deno-n")] {
        let repo = repository(&[&[MONOREPO], &all[first..]].concat());
        // These tags have the names of the directories.
        git(repo.path(), &["tag", "-d", "a@1.0.0", "m@1.0.0"]);
        assert_eq!(planned_names(repo.path()), [expected]);
    }
}
