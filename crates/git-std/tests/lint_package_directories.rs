mod version_file_support;
use version_file_support::{git, repository, std_command, text};

const CONFIG: &str = "monorepo = true\nstrict = true\n";
const NPM: &str = r#"{"workspaces":{"packages":["libs/*"]}}"#;
const WEB: &str = r#"{"name":"@s/web","version":"1.4.2"}"#;

fn lint(config: &str, files: &[(&str, &str)], scope: &str, code: i32) {
    let repo = repository(&[&[(".git-std.toml", config)], files].concat());
    let output = std_command(repo.path(), &["lint", &format!("fix({scope}): change")]);
    assert_eq!(output.status.code(), Some(code), "{output:?}");
}

#[test]
fn npm_directory_scope() {
    lint(
        CONFIG,
        &[("package.json", NPM), ("libs/web/package.json", WEB)],
        "web",
        0,
    );
}

#[test]
fn npm_package_name_scope() {
    lint(
        CONFIG,
        &[("package.json", NPM), ("libs/web/package.json", WEB)],
        "@s/web",
        0,
    );
}

#[test]
fn npm_directory_in_range() {
    let repo = repository(&[
        (".git-std.toml", CONFIG),
        ("package.json", NPM),
        ("libs/web/package.json", WEB),
    ]);
    git(
        repo.path(),
        &["commit", "--allow-empty", "-m", "fix(web): change"],
    );
    let output = std_command(repo.path(), &["lint", "--range", "HEAD~1..HEAD"]);
    assert!(output.status.success(), "{output:?}");
}

#[test]
fn deno_root_comment_libs() {
    lint(
        CONFIG,
        &[
            ("deno.json", "{// comment\n\"workspace\":[\"libs/web\"]}"),
            ("libs/web/deno.json", WEB),
        ],
        "web",
        0,
    );
}

#[test]
fn deno_member_comment() {
    lint(
        CONFIG,
        &[
            ("deno.json", r#"{"workspace":["apps/web"]}"#),
            ("apps/web/deno.json", "{// comment\n\"name\":\"@s/web\"}"),
        ],
        "web",
        0,
    );
}

#[test]
fn deno_root_comment_apps() {
    lint(
        CONFIG,
        &[
            ("deno.json", "{// comment\n\"workspace\":[\"apps/web\"]}"),
            ("apps/web/deno.json", WEB),
        ],
        "web",
        0,
    );
}

#[test]
fn excluded_directory() {
    lint(
        CONFIG,
        &[
            ("package.json", r#"{"workspaces":["libs/*","!libs/old"]}"#),
            ("libs/a/package.json", "{}"),
            ("libs/old/package.json", "{}"),
        ],
        "old",
        0,
    );
}

#[test]
fn explicit_scope_list() {
    lint(
        "monorepo=true\nstrict=true\nscopes=['ci']",
        &[
            (
                "package.json",
                r#"{"workspaces":{"packages":["packages/*"]}}"#,
            ),
            ("packages/web/package.json", WEB),
        ],
        "web",
        0,
    );
}

#[test]
fn unlisted_directory_with_version_file() {
    let files = [
        ("deno.json", "{// comment\n\"workspace\":[\"libs/web\"]}"),
        ("libs/web/deno.json", WEB),
        ("libs/tool/VERSION", "1.0.0"),
        ("libs/notes/README.md", ""),
    ];
    lint(CONFIG, &files, "tool", 0);
}

#[test]
fn unlisted_directory_without_version_file() {
    lint(
        CONFIG,
        &[
            ("deno.json", "{// comment\n\"workspace\":[\"libs/web\"]}"),
            ("libs/web/deno.json", WEB),
            ("libs/notes/README.md", ""),
        ],
        "notes",
        1,
    );
}

#[test]
fn auto_scope_in_monorepo() {
    lint(
        "monorepo=true\nstrict=true\nscopes='auto'",
        &[("package.json", NPM), ("libs/web/package.json", WEB)],
        "web",
        0,
    );
}

#[test]
fn auto_scope_without_monorepo() {
    lint(
        "strict=true\nscopes='auto'",
        &[
            ("libs/web/package.json", WEB),
            ("crates/api/VERSION", "1.0.0"),
        ],
        "web",
        1,
    );
}

#[test]
fn explicit_package_does_not_add_directory_scope() {
    lint(
        "monorepo=true\nstrict=true\n[[packages]]\nname='@s/web'\npath='libs/web'",
        &[("libs/web/package.json", WEB)],
        "web",
        1,
    );
}

#[test]
fn context_lists_both_names() {
    for (scopes, expected) in [
        ("", "Scopes: @s/web, root, web (required, strict)"),
        (
            "scopes=\"auto\"\n",
            "Scopes: @s/web, root, web (required, strict)",
        ),
        (
            "scopes=[\"ci\"]\n",
            "Scopes: @s/web, ci, root, web (required, strict)",
        ),
    ] {
        let config = format!("{scopes}{CONFIG}");
        let repo = repository(&[
            (".git-std.toml", config.as_str()),
            ("package.json", NPM),
            ("libs/web/package.json", WEB),
        ]);
        std::fs::write(repo.path().join("libs/web/index.js"), "").unwrap();
        git(repo.path(), &["add", "."]);
        let output = std_command(repo.path(), &["--context"]);
        assert!(output.status.success(), "{output:?}");
        let rendered = text(&output.stdout);
        let line = rendered.lines().find(|line| line.starts_with("Scopes:"));
        assert_eq!(line, Some(expected), "{rendered}");
        assert!(!rendered.contains("Staged path"), "{rendered}");
    }
}

/// `web` is the directory of a package, and the others are directories with a version file.
#[test]
fn each_source_of_directory_scopes_in_each_form() {
    for scopes in ["", "scopes=['ci']\n", "scopes='auto'\n"] {
        let config = format!("{scopes}{CONFIG}");
        let repo = repository(&[
            (".git-std.toml", config.as_str()),
            ("package.json", r#"{"workspaces":["apps/*"]}"#),
            ("apps/web/package.json", WEB),
            ("apps/unlisted/VERSION", "1.0.0"),
            ("crates/in-crates/VERSION", "1.0.0"),
            ("packages/in-packages/VERSION", "1.0.0"),
            ("modules/in-modules/VERSION", "1.0.0"),
            ("libs/in-libs/VERSION", "1.0.0"),
        ]);
        for (scope, code) in [
            ("web", 0),
            ("in-crates", 0),
            ("in-packages", 0),
            ("in-modules", 0),
            ("in-libs", 0),
            ("unlisted", 1),
        ] {
            let message = format!("fix({scope}): change");
            let output = std_command(repo.path(), &["lint", &message]);
            assert_eq!(output.status.code(), Some(code), "{config}{output:?}");
        }
    }
}

#[test]
fn context_scopes_line_without_strict_and_without_scopes() {
    let config = "monorepo = true\n";
    let files = [
        (".git-std.toml", config),
        ("package.json", NPM),
        ("libs/web/package.json", WEB),
    ];
    for (files, expected) in [
        (&files[..], Some("Scopes: @s/web, root, web (optional)")),
        (&files[..1], None),
    ] {
        let repo = repository(files);
        let output = std_command(repo.path(), &["--context"]);
        let rendered = text(&output.stdout);
        let line = rendered.lines().find(|line| line.starts_with("Scopes:"));
        assert_eq!(line, expected, "{rendered}");
    }
}
