//! The packages of a monorepo are the ones that both `npm pkg get name --workspaces` and
//! `yarn workspaces list` of yarn 4 list, with the exceptions that `docs/SPEC.md` names.

mod version_file_support;

use std::path::Path;
use version_file_support::*;

const MONOREPO: (&str, &str) = (".git-std.toml", "monorepo = true\n");

/// A repository with the npm workspace `entries` and a package in each of `directories`.
/// The name of a package is its directory.
fn workspace(entries: &str, directories: &[&str]) -> tempfile::TempDir {
    let mut files = vec![
        ("package.json".to_string(), root(entries)),
        (MONOREPO.0.to_string(), MONOREPO.1.to_string()),
    ];
    for directory in directories {
        let manifest = format!("{{\"name\": \"{directory}\", \"version\": \"1.0.0\"}}");
        files.push((format!("{directory}/package.json"), manifest));
    }
    let files: Vec<_> = files
        .iter()
        .map(|(name, text)| (&**name, &**text))
        .collect();
    repository_without_tag_of_a(&files)
}

fn root(entries: &str) -> String {
    format!("{{\"workspaces\": {entries}}}")
}

/// The names of the packages that a bump without tags would release, or the
/// message of the failure.
fn planned(repo: &Path) -> Result<Vec<String>, String> {
    let output = std_command(repo, &["bump", "--dry-run", "--no-tag", "--format", "json"]);
    let plan: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let Some(packages) = plan["packages"].as_array() else {
        return Err(plan["diagnostics"][0]["message"].to_string());
    };
    let names = packages
        .iter()
        .map(|package| package["name"].as_str().unwrap().to_string());
    let mut names: Vec<_> = names.collect();
    names.sort();
    Ok(names)
}

#[test]
fn the_packages_are_the_ones_that_npm_and_yarn_list() {
    let repo = workspace(
        "[]",
        &[
            "packages/.old",
            "packages/a",
            "packages/a/node_modules/x",
            "packages/a/sub",
            "packages/b",
            "packages/template",
            "packages/x",
            ".tools/z",
        ],
    );
    let mut failures = Vec::new();
    for (entries, expected) in [
        // An exclusion. Its position in the list has no effect.
        (r#"["packages/*", "!packages/template"]"#, "a b x"),
        (r#"["!packages/template", "packages/*"]"#, "a b x"),
        (r#"["packages/*", "!./packages/template/"]"#, "a b x"),
        (r#"["packages/*", "!packages/template/**"]"#, "a b x"),
        (r#"["packages/*", "!**/template"]"#, "a b x"),
        (r#"["packages/*", "!packages/{a,template}"]"#, "b x"),
        (r#"["packages/*", "!packages/[^a]*e"]"#, "a b x"),
        (r#"["packages/*", "!packages/t**"]"#, "a b x"),
        (r#"["packages/*", "!packages/a/../template"]"#, "a b x"),
        (r#"["packages/*", "!Packages/A"]"#, "b template x"),
        (
            r#"["packages/*", "!packages/a", "packages/a"]"#,
            "b template x",
        ),
        (r#"["packages/a", "packages/b", "!packages/a"]"#, "b"),
        (r#"["packages/*", "!!packages/a"]"#, "a b template x"),
        // yarn does not enter a directory if an exclusion without a wildcard at its end
        // matches it.
        (r#"["packages/**", "!packages/a"]"#, "b template x"),
        (r#"["packages/**", "!**/a"]"#, "b template x"),
        (r#"["packages/**", "!packages/{a,b}"]"#, "template x"),
        (r#"["packages/**", "!packages/?"]"#, "a/sub template"),
        (r#"["packages/**", "!packages/[ab]"]"#, "a/sub template x"),
        (r#"["packages/**", "!packages/a/"]"#, "a/sub b template x"),
        // Without the last entry, the exclusion would remove `packages/*`, as below.
        (r#"["packages/*", "!packages/?", "packages/a"]"#, "template"),
        // The exclusion matches the text of `packages/*` and removes this entry.
        (
            r#"["packages/*", "!packages/?", "packages/a/sub"]"#,
            "a/sub",
        ),
        // A hidden name.
        (r#"["packages/*"]"#, "a b template x"),
        (r#"["packages/a", "packages/.old"]"#, ".old a"),
        (r#"["packages/.*", "packages/a"]"#, ".old a"),
        (r#"["packages/.*/*", "packages/b"]"#, "b"),
        // `node_modules`
        (r#"["packages/**"]"#, "a a/sub b template x"),
        (r#"["packages/a/*/*", "packages/b"]"#, "b"),
        (r#"["packages/a", "packages/a/node_modules/x"]"#, "a"),
        (r#"["packages/a/**"]"#, "a a/sub"),
        // The spelling of the entries.
        (r#"["/packages/?"]"#, "a b x"),
        (r#"["./packages/?/"]"#, "a b x"),
        (r#"["packages\\?"]"#, "a b x"),
        (r#"["packages/{a,b}"]"#, "a b"),
        (r#"["packages/[^a]"]"#, "b x"),
        (r#"["packages/t**"]"#, "template"),
        (r#"["packages/***"]"#, "a b template x"),
        (r#"{"packages": ["packages/?"], "nohoist": []}"#, "a b x"),
    ] {
        std::fs::write(repo.path().join("package.json"), root(entries)).unwrap();
        let expected: Vec<_> = expected
            .split(' ')
            .map(|name| format!("packages/{name}"))
            .collect();
        let actual = planned(repo.path());
        if actual.as_ref() != Ok(&expected) {
            failures.push(format!("{entries}: {actual:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// yarn looks for the directories of an entry from its part before the first wildcard, and
/// does not enter a directory that an exclusion matches. If one entry starts with a
/// wildcard, yarn looks for all entries with a wildcard from the root.
#[test]
fn an_entry_that_starts_in_an_excluded_directory_gives_members() {
    let repo = workspace(
        "[]",
        &[
            "apps/docs",
            "apps/web",
            "apps/web/e2e",
            "apps/web/e2e/deep",
            "libs/core",
            "libs/core/sub",
            "packages/.old/a/b",
            "packages/a",
            "packages/a/sub",
            "packages/internal",
        ],
    );
    let mut failures = Vec::new();
    for (entries, expected) in [
        (
            r#"["apps/*", "apps/web/e2e", "!apps/web"]"#,
            "apps/docs apps/web/e2e",
        ),
        (
            r#"["apps/*", "apps/web/*", "!apps/web"]"#,
            "apps/docs apps/web/e2e",
        ),
        (
            r#"["apps/docs", "apps/web/**", "!apps/web"]"#,
            "apps/docs apps/web/e2e apps/web/e2e/deep",
        ),
        (r#"["libs/**", "!libs"]"#, "libs/core libs/core/sub"),
        (
            r#"["packages/a", "packages/a/*", "!packages/a"]"#,
            "packages/a/sub",
        ),
        (
            r#"["apps/**", "apps/web/*", "!apps/web"]"#,
            "apps/docs apps/web/e2e",
        ),
        (r#"["{x,y}", "apps/web/*", "!apps/web"]"#, "apps/web/e2e"),
        (r#"["/*", "apps/web/*", "!apps/web"]"#, "apps/web/e2e"),
        (r#"["*", "apps/*", "apps/web/*", "!apps/web"]"#, "apps/docs"),
        (
            r#"["{x,*}", "apps/docs", "apps/web/*", "!apps/web"]"#,
            "apps/docs",
        ),
        (r#"["**/docs", "apps/web/**", "!apps/web"]"#, "apps/docs"),
        (r#"["*", "apps/web/e2e", "!apps/web"]"#, "apps/web/e2e"),
        // For yarn, `apps/web` does not match `apps/web/`. For npm, a later entry with this
        // text cancels the exclusion.
        (
            r#"["apps/*", "!apps/web", "apps/web/"]"#,
            "apps/docs apps/web",
        ),
        (
            r#"["apps/*", "!**/we?", "apps/web/"]"#,
            "apps/docs apps/web",
        ),
        (r#"["apps/*", "apps/web/", "!apps/web"]"#, "apps/docs"),
        (r#"["apps/*", "!apps/web/", "apps/web/"]"#, "apps/docs"),
        (r#"["apps/*", "!apps/w*", "apps/web/"]"#, "apps/docs"),
        (r#"["apps/*", "!apps/we[ab]", "apps/web/"]"#, "apps/docs"),
        (r#"["apps/*", "!apps/web", "apps/w*/"]"#, "apps/docs"),
        // `libs/*/*` does not match the text of `libs/**/`.
        (r#"["libs/**/", "!libs/*/*"]"#, "libs/core"),
        // A wrong letter case, a hidden name, `.` or `..` does not stop the search.
        (
            r#"["apps/**", "!x/../apps/web"]"#,
            "apps/docs apps/web/e2e apps/web/e2e/deep",
        ),
        (
            r#"["apps/**", "!apps/./web"]"#,
            "apps/docs apps/web/e2e apps/web/e2e/deep",
        ),
        (
            r#"["apps/**", "!apps/WEB"]"#,
            "apps/docs apps/web/e2e apps/web/e2e/deep",
        ),
        (r#"["packages/.old/**", "!**/a"]"#, "packages/.old/a/b"),
    ] {
        std::fs::write(repo.path().join("package.json"), root(entries)).unwrap();
        let expected: Vec<_> = expected.split(' ').map(String::from).collect();
        let actual = planned(repo.path());
        if actual.as_ref() != Ok(&expected) {
            failures.push(format!("{entries}: {actual:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// npm can read these entries.
#[test]
fn an_entry_that_git_std_cannot_read_stops_the_bump() {
    for (entries, entry) in [
        (r#"["packages/*", "!packages/@(a|b)"]"#, "!packages/@(a|b)"),
        (
            r#"["packages/*", "!packages/{a,{b,x}}"]"#,
            "!packages/{a,{b,x}}",
        ),
        (r#"["packages/*", "!packages/{a..b}"]"#, "!packages/{a..b}"),
        (r#"["packages/*", "!packages/*/../a"]"#, "!packages/*/../a"),
        (r#"["packages/*", "!packages/a/."]"#, "!packages/a/."),
        // The message is compared with `/` in place of `\`.
        (r#"["packages/*", "!packages\\a"]"#, "!packages/a"),
        (
            r#"["packages/*", "!packages/[[:alpha:]]"]"#,
            "!packages/[[:alpha:]]",
        ),
        (r#"["packages/a", "packages/+(b)"]"#, "packages/+(b)"),
    ] {
        let repo = workspace(entries, &["packages/a", "packages/b"]);
        let message = format!(
            "cannot read package.json: the entry '{entry}' of workspaces has a pattern that \
             git-std does not support (list the packages in [[packages]])"
        );
        assert_stops_with(repo.path(), entry, "GITSTD-IO-READ", &message);
        let context = text(&succeeds(repo.path(), &["--context"]).stdout);
        assert!(context.contains("packages/a"), "{context}");
    }
}

/// The scan for version files does not release a directory that npm excludes.
#[test]
fn an_excluded_directory_is_not_found_by_the_scan() {
    for (entries, directory) in [
        (r#"["packages/*", "!packages/a"]"#, "packages/a"),
        (r#"["packages/*"]"#, "packages/.old"),
        (r#"["packages/a", "!packages/a"]"#, "packages/a"),
        (r#"["apps/*", "!packages/a"]"#, "packages/a"),
        (r#"["packages/*", "!**/", "packages/a"]"#, "packages/a"),
        (r#"["apps/*", "!packages"]"#, "packages/a"),
        // `packages/b` removes only the first exclusion: npm does not compare the one after
        // a removed one. This one then removes `packages/**`.
        (
            r#"["packages/**", "!packages/b", "!packages/*", "packages/b"]"#,
            "packages/a/sub",
        ),
    ] {
        let repo = workspace(entries, &[directory]);
        let error = planned(repo.path()).unwrap_err();
        assert!(error.contains("no packages found"), "{entries}: {error}");
    }
}

/// An exclusion applies to npm packages.
#[test]
fn an_excluded_directory_without_a_package_json_is_found_by_the_scan() {
    let entries = r#"["nothing/*", "!packages/a"]"#;
    let version = ("packages/a/VERSION", "1.0.0\n");
    let repo = repository_without_tag_of_a(&[MONOREPO, ("package.json", &root(entries)), version]);
    assert_eq!(planned(repo.path()), Ok(vec!["a".to_string()]));
}

/// If the rules of npm and yarn leave none of the directories that the list matches, the scan
/// does not release other directories.
#[test]
fn a_list_whose_directories_are_all_excluded_stops_the_bump() {
    let directories = ["apps/web/e2e", "apps/web", "packages/a"];
    let cause = "no packages found: the workspace list in package.json gives no package";
    let deno_without_package = "{\"workspace\": [\"nothing/*\"]}";
    for (entries, directories) in [
        (r#"["apps/*/*", "!apps/web"]"#, &directories[..]),
        (r#"["apps/*", "!apps/*"]"#, &directories),
        (r#"["packages/*", "!packages/a"]"#, &directories),
        (r#"["packages/*"]"#, &["packages/.old"]),
    ] {
        let repo = workspace(entries, directories);
        let version = repo.path().join("libs/tool/VERSION");
        std::fs::create_dir_all(version.parent().unwrap()).unwrap();
        std::fs::write(version, "1.0.0\n").unwrap();
        for deno in [None, Some(deno_without_package)] {
            if let Some(deno) = deno {
                std::fs::write(repo.path().join("deno.json"), deno).unwrap();
            }
            git(repo.path(), &["add", "."]);
            git(repo.path(), &["commit", "--quiet", "-m", "feat: add"]);
            let refs = git(repo.path(), &["for-each-ref"]);
            for args in [&["bump"][..], &["bump", "--dry-run"], &["bump", "--stable"]] {
                let output = std_command(repo.path(), args);
                assert_eq!(
                    output.status.code(),
                    Some(2),
                    "{entries} {args:?}: {output:?}"
                );
                let error = text(&output.stderr);
                assert!(error.contains(cause), "{entries} {args:?}: {error}");
                assert_eq!(
                    git(repo.path(), &["for-each-ref"]),
                    refs,
                    "{entries} {args:?}"
                );
            }
        }
    }
}

/// The workspace of Deno decides, or else the scan.
#[test]
fn another_list_decides_if_the_npm_list_gives_no_package() {
    for (entries, deno, expected) in [
        (r#"["apps/*", "!apps/*"]"#, r#"["apps/*"]"#, "d"),
        (r#"["nothing/*"]"#, r#"["apps/*"]"#, "d"),
        (r#"["nothing/*"]"#, "[]", "b"),
        (r#"["nothing/*", "!nothing/a"]"#, "[]", "b"),
        ("[]", "[]", "b"),
        // A member without a name.
        (r#"["c"]"#, "[]", "b"),
    ] {
        let repo = workspace(entries, &["apps/d", "packages/b"]);
        let deno = format!("{{\"workspace\": {deno}}}");
        std::fs::write(repo.path().join("deno.json"), deno).unwrap();
        std::fs::create_dir(repo.path().join("c")).unwrap();
        std::fs::write(repo.path().join("c/package.json"), "{}").unwrap();
        let expected = Ok(vec![expected.to_string()]);
        assert_eq!(planned(repo.path()), expected, "{entries}");
    }
}

/// The name of a member in a directory that npm ignores is no second package.
#[test]
fn an_ignored_directory_can_have_the_name_of_a_member() {
    let web = "{\"name\": \"@s/a\", \"version\": \"1.0.0\"}";
    for (entries, directory) in [
        (r#"["packages/*", "!packages/old"]"#, "packages/old"),
        (r#"["packages/**"]"#, "packages/b/node_modules/@s/a"),
        (r#"["packages/*"]"#, "packages/.t"),
    ] {
        let repo = repository_without_tag_of_a(&[
            MONOREPO,
            ("package.json", &root(entries)),
            ("packages/a/package.json", web),
            (&format!("{directory}/package.json"), web),
        ]);
        assert_eq!(
            planned(repo.path()),
            Ok(vec!["@s/a".to_string()]),
            "{entries}"
        );
    }
}

/// Commits still happen in an excluded directory.
#[test]
fn an_excluded_directory_is_a_scope_but_not_a_package() {
    let repo = repository(&[
        MONOREPO,
        ("package.json", &root(r#"["apps/*", "!apps/old"]"#)),
        (
            "apps/a/package.json",
            "{\"name\": \"app\", \"version\": \"1.0.0\"}",
        ),
        (
            "apps/old/package.json",
            "{\"name\": \"old-app\", \"version\": \"1.0.0\"}",
        ),
        (
            "apps/.t/package.json",
            "{\"name\": \"hidden-app\", \"version\": \"1.0.0\"}",
        ),
    ]);
    for scope in ["app", "old-app", "hidden-app"] {
        succeeds(
            repo.path(),
            &["lint", "--strict", &format!("fix({scope}): change")],
        );
    }
    let context = text(&succeeds(repo.path(), &["--context"]).stdout);
    assert!(context.contains("Other:    app\n"), "{context}");
    succeeds(repo.path(), &["changelog", "--package", "app"]);
    let output = std_command(repo.path(), &["changelog", "--package", "old-app"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
}

/// An older version of git-std released the excluded directory too.
#[test]
fn the_tags_of_an_older_release_with_an_excluded_directory_are_accepted() {
    let repo = repository(&[
        MONOREPO,
        ("package.json", &root(r#"["/packages/*", "!packages/old"]"#)),
        (
            "packages/a/package.json",
            "{\"name\": \"@s/a\", \"version\": \"2.0.0\"}",
        ),
        (
            "packages/old/package.json",
            "{\"name\": \"old\", \"version\": \"3.0.0\"}",
        ),
    ]);
    let subject = "chore(release): @s/a@2.0.0, old@3.0.0";
    git(
        repo.path(),
        &["commit", "--quiet", "--allow-empty", "-m", subject],
    );
    succeeds(repo.path(), &["tag", "HEAD"]);
    let tags = git(repo.path(), &["tag", "--points-at", "HEAD"]);
    assert_eq!(tags, "@s/a@2.0.0\nold@3.0.0\n");
}

/// `.*` also matches `.`, but only an entry such as `.` names the root.
#[test]
fn a_pattern_for_hidden_names_does_not_give_the_root() {
    let named = |name: &str| format!("{{\"name\": \"{name}\", \"version\": \"1.0.0\"}}");
    for (entries, is_root_member) in [
        (r#"["packages/*", ".*"]"#, false),
        (r#"["packages/*", "./.*/"]"#, false),
        (r#"["{.*,packages/*}"]"#, false),
        (r#"[".", "packages/*", ".*"]"#, true),
    ] {
        let root =
            format!("{{\"name\": \"base\", \"version\": \"1.0.0\", \"workspaces\": {entries}}}");
        let repo = repository_without_tag_of_a(&[
            MONOREPO,
            ("package.json", &root),
            ("packages/a/package.json", &named("@s/a")),
            (".storybook/package.json", &named("book")),
        ]);
        let path = repo.path();
        let lint = std_command(path, &["lint", "--strict", "fix(base): change"]);
        assert_eq!(lint.status.success(), is_root_member, "{entries}: {lint:?}");
        succeeds(path, &["bump", "--no-tag"]);
        succeeds(path, &["tag", "HEAD"]);
        let tags = git(path, &["tag", "--points-at", "HEAD"]);
        assert_eq!(tags, "@s/a@1.1.0\nbook@1.1.0\nv1.1.0\n", "{entries}");
    }
}
