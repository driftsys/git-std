mod version_file_support;
use version_file_support::*;

fn invalid(name: &str) -> String {
    format!(
        "'{name}' is not a valid tag name (change the name of the package, \
             versioning.tag_template or versioning.tag_prefix)"
    )
}

fn package(name: &str, path: &str) -> tempfile::TempDir {
    let manifest = format!(r#"{{"name":"{name}","version":"1.0.0"}}"#);
    let workspace = format!(r#"{{"workspace":["{path}","m"]}}"#);
    repository_without_tag_of_a(&[
        (".git-std.toml", "monorepo = true"),
        ("deno.json", &workspace),
        (&format!("{path}/deno.json"), &manifest),
        ("m/VERSION", "1.0.0"),
    ])
}

#[test]
fn invalid_package_json() {
    for name in ["My Web", "-a"] {
        let repo = package(name, "a");
        let output = std_command(repo.path(), &["bump", "--format", "json"]);
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        assert!(output.stderr.is_empty());
        let doc: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(doc["exit_code"], 2);
        assert_eq!(doc["diagnostics"][0]["code"], "GITSTD-BUMP-PLAN");
        assert_eq!(
            doc["diagnostics"][0]["message"],
            invalid(&format!("{name}@1.1.0"))
        );
    }
}

#[test]
fn invalid_package_without_tags() {
    for option in ["--no-tag", "--no-commit"] {
        let repo = package("My Web", "a");
        succeeds(repo.path(), &["bump", option]);
    }
}

#[test]
fn unplanned_invalid_package() {
    let repo = repository_without_tag_of_a(&[
        (".git-std.toml", "monorepo = true"),
        ("deno.json", r#"{"workspace":["m"]}"#),
        ("m/deno.json", r#"{"name":"m","version":"1.0.0"}"#),
    ]);
    let dir = repo.path();
    std::fs::write(dir.join("deno.json"), r#"{"workspace":["m","n"]}"#).unwrap();
    std::fs::write(
        dir.join("n/deno.json"),
        r#"{"name":"My Web","version":"1.0.0"}"#,
    )
    .unwrap();
    git(dir, &["add", "."]);
    git(dir, &["commit", "-m", "chore: register package"]);
    succeeds(dir, &["bump"]);
    let tags = git(dir, &["tag", "-l"]);
    assert!(tags.lines().any(|tag| tag == "m@1.1.0"), "{tags}");
    assert!(!tags.lines().any(|tag| tag.starts_with("My Web")), "{tags}");
}

#[test]
fn invalid_root_and_project() {
    for monorepo in [false, true] {
        let config = format!(
            "monorepo = {monorepo}\n[versioning]\ntag_prefix = 'rel v'\n[[packages]]\nname = 'a'\npath = 'a'\n"
        );
        let repo = repository(&[
            (".git-std.toml", &config),
            ("VERSION", "1.0.0"),
            ("a/VERSION", "1.0.0"),
        ]);
        let dir = repo.path();
        let refs = git(dir, &["for-each-ref"]);
        for args in [&["bump"][..], &["bump", "--stable"]] {
            let output = std_command(dir, args);
            assert_eq!(output.status.code(), Some(2), "{output:?}");
            assert!(
                text(&output.stderr).contains(&invalid(if args.contains(&"--stable") {
                    "rel v2.0.0"
                } else {
                    "rel v1.1.0"
                })),
                "{output:?}"
            );
            assert_eq!(git(dir, &["for-each-ref"]), refs);
            assert_eq!(git(dir, &["status", "--porcelain"]), "");
        }
        for option in ["--next", "--label"] {
            let output = std_command(dir, &["version", option]);
            assert_eq!(output.status.code(), Some(1), "{output:?}");
            assert_eq!(
                text(&output.stderr),
                format!("error: {}\n", invalid("rel v1.1.0"))
            );
        }
    }
}

#[test]
fn stable_without_tag_accepts_an_invalid_name() {
    let repo = repository(&[
        (".git-std.toml", "[versioning]\ntag_prefix = 'rel v'"),
        ("VERSION", "1.0.0"),
    ]);
    succeeds(repo.path(), &["bump", "--stable", "--no-tag"]);
}

#[test]
fn invalid_tag_warns_json() {
    // A leading dash is accepted in a ref, but not by git tag.
    let repo = repository(&[
        (".git-std.toml", "[versioning]\ntag_prefix = '-v'"),
        ("VERSION", "1.0.0"),
    ]);
    let dir = repo.path();
    git(dir, &["update-ref", "refs/tags/-v1.0.0", "HEAD~"]);
    let output = succeeds(dir, &["version", "--next", "--format", "json"]);
    assert!(output.stderr.is_empty());
    let doc: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(doc["version"], "1.0.0");
    assert_eq!(doc["next"], serde_json::Value::Null);
    assert_eq!(
        doc["diagnostics"],
        serde_json::json!([{
            "code": "GITSTD-BUMP-PLAN", "severity": "warning",
            "message": invalid("-v1.1.0")
        }])
    );
}
