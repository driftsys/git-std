mod tag_support;
use tag_support::*;

fn manifest_repo(name: &str, content: &str) -> tempfile::TempDir {
    let r = repo("", "1.2.3", "chore: initial");
    git(r.path(), &["rm", "VERSION"]);
    std::fs::write(r.path().join(name), content).unwrap();
    git(r.path(), &["add", "."]);
    git(r.path(), &["commit", "-m", "chore(release): 1.2.3"]);
    r
}

#[test]
fn jsonc_comments_cannot_override_structural_version_authority() {
    for name in ["deno.json", "deno.jsonc", "project.json"] {
        for (content, basis) in [
            (r#"{/* "version":"0.0.1" */ "version":"1.2.3"}"#, "manifest"),
            (
                r#"{/* "version":"0.0.1" */ "name":"example"}"#,
                "release_subject",
            ),
            (
                r#"{"nested":{"version":"0.0.1"}, "name":"example"}"#,
                "release_subject",
            ),
        ] {
            let r = manifest_repo(name, content);
            let value = ok(tag(r.path(), &["HEAD", "--format", "json"]));
            assert_eq!(
                value["tags"][0]["version_basis"], basis,
                "{name}: {content}"
            );
            assert_eq!(
                git(r.path(), &["rev-parse", "v1.2.3^{}"]),
                git(r.path(), &["rev-parse", "HEAD"])
            );
        }
    }
}

/// The bump releases such files.
#[test]
fn a_package_json_that_npm_accepts_is_checked() {
    let deep = format!("{{\"x\":{}{}, ", "[".repeat(200), "]".repeat(200));
    for start in [
        "\u{feff}{",
        "{\"x\":1e999, ",
        "{\"x\":\"\\ud800\", ",
        "{\"\\ud800\":1, ",
        &deep,
    ] {
        let r = manifest_repo("package.json", &format!("{start}\"version\":\"1.2.3\"}}"));
        let value = ok(tag(r.path(), &["HEAD", "--format", "json"]));
        assert_eq!(value["tags"][0]["version_basis"], "manifest");

        let r = manifest_repo("package.json", &format!("{start}\"version\":\"9.9.9\"}}"));
        let output = tag(r.path(), &["HEAD"]);
        assert_eq!(output.status.code(), Some(1), "{start}");
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(
            error.contains("version mismatch in package.json"),
            "{error}"
        );
    }
}

#[test]
fn a_package_json_that_is_not_usable_is_named() {
    for (content, message) in [
        ("{\"version\":\"1.2.3\"", "invalid package.json: "),
        (
            "{\"version\":\"1.2.3\",}",
            "invalid package.json: trailing comma at line 1 column 20",
        ),
        (
            "\u{feff}{\"version\":\"1.2.3\",}",
            "invalid package.json: trailing comma at line 1 column 20",
        ),
        // npm accepts the number.
        (
            "{\"x\":1e999,\"version\":\"1.2.3\",}",
            "invalid package.json: trailing comma at line 1 column 30",
        ),
        (
            "{\"x\":\"\\ud800\",\"y\":[1,]}",
            "invalid package.json: expected value at line 1 column 22",
        ),
        ("[]", "package.json must contain an object"),
        (
            "{\"version\":1}",
            "version in package.json must be a string",
        ),
        (
            "{\"version\":null}",
            "version in package.json must be a string",
        ),
    ] {
        let r = manifest_repo("package.json", content);
        let output = tag(r.path(), &["HEAD"]);
        assert_eq!(output.status.code(), Some(1), "{content}");
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(error.contains(message), "{error}");
    }
}

#[test]
fn mismatched_structural_manifest_versions_refuse_without_ref_changes() {
    for (name, content) in [
        ("package.json", r#"{"version":"9.9.9"}"#),
        ("project.json", r#"{/* comment */ "version":"9.9.9"}"#),
        ("deno.json", r#"{/* comment */ "version":"9.9.9"}"#),
        ("deno.jsonc", r#"{/* comment */ "version":"9.9.9"}"#),
        ("project.yaml", "version: '9.9.9'\n"),
        ("project.yml", "version: '9.9.9'\n"),
        ("pubspec.yaml", "version: '9.9.9+7'\n"),
    ] {
        let r = manifest_repo(name, content);
        let before = git(r.path(), &["show-ref"]);
        let out = tag(r.path(), &["HEAD"]);
        assert_eq!(out.status.code(), Some(1), "{name}: {out:?}");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("version mismatch"),
            "{name}: {out:?}"
        );
        assert_eq!(git(r.path(), &["show-ref"]), before);
    }
}

#[test]
fn strict_json_and_yaml_mapping_requirements_are_enforced() {
    for (name, content) in [
        ("package.json", r#"{/* comment */ "version":"1.2.3"}"#),
        ("package.json", r#"{"version":"1.2.3",}"#),
        ("project.yaml", "- version: 1.2.3\n"),
        ("pubspec.yaml", "1.2.3\n"),
    ] {
        let r = manifest_repo(name, content);
        let before = git(r.path(), &["show-ref"]);
        assert_eq!(tag(r.path(), &["HEAD"]).status.code(), Some(1));
        assert_eq!(git(r.path(), &["show-ref"]), before);
    }
}

/// The version of Poetry counts if the project has none, as in `git std bump`.
#[test]
fn the_poetry_version_is_checked_if_the_project_has_none() {
    let poetry = |version: &str| format!("[tool.poetry]\nversion = \"{version}\"\n");
    let without = "[project]\nname = \"a\"\ndynamic = [\"version\"]\n\n";
    let project = "[project]\nname = \"a\"\nversion = \"1.2.3\"\n\n";
    for (content, is_accepted) in [
        (poetry("9.9.9"), false),
        (format!("{without}{}", poetry("9.9.9")), false),
        (poetry("1.2.3"), true),
        (format!("{without}{}", poetry("1.2.3")), true),
        (format!("{project}{}", poetry("9.9.9")), true),
        (format!("{}\n{project}", poetry("9.9.9")), true),
    ] {
        let r = manifest_repo("pyproject.toml", &content);
        let before = git(r.path(), &["show-ref"]);
        let output = tag(r.path(), &["HEAD", "--format", "json"]);
        if is_accepted {
            let value = ok(output);
            assert_eq!(value["tags"][0]["version_basis"], "manifest", "{content}");
        } else {
            assert_eq!(output.status.code(), Some(1), "{content}: {output:?}");
            assert_eq!(git(r.path(), &["show-ref"]), before, "{content}");
            let output = tag(r.path(), &["HEAD"]);
            let error = String::from_utf8_lossy(&output.stderr);
            let expected = "version mismatch in pyproject.toml: expected 1.2.3, found 9.9.9";
            assert!(error.contains(expected), "{content}: {error}");
        }
    }
}
