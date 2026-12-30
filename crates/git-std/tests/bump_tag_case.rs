mod version_file_support;
use version_file_support::*;

const CONFIG: &str = "monorepo = true\n[[packages]]\nname = 'Web'\npath = 'a'\n[[packages]]\nname = 'web'\npath = 'm'\n";
const COLLISION: &str = "the package 'Web' and the package 'web' would get the tags 'Web@1.1.0' and 'web@1.1.0', which are one tag on a file system that ignores letter case (change the name of a package, versioning.tag_template or versioning.tag_prefix)";

fn pair(version: &str) -> tempfile::TempDir {
    let repo = repository(&[
        (".git-std.toml", CONFIG),
        ("a/VERSION", "1.0.0"),
        ("m/VERSION", version),
    ]);
    git(repo.path(), &["config", "core.ignorecase", "true"]);
    repo
}

#[test]
fn planned_case_json() {
    let repo = pair("1.0.0");
    let output = std_command(repo.path(), &["bump", "--format", "json"]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(output.stderr.is_empty());
    let doc: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(doc["exit_code"], 2);
    assert_eq!(doc["diagnostics"][0]["code"], "GITSTD-BUMP-PLAN");
    assert_eq!(doc["diagnostics"][0]["message"], COLLISION);
}

#[test]
fn root_and_package_tags_differ_in_case() {
    let config = "monorepo = true\n[versioning]\ntag_template = 'V{version}'\n[[packages]]\nname = 'one'\npath = 'a'\n";
    let repo = repository(&[
        (".git-std.toml", config),
        ("VERSION", "1.0.0"),
        ("a/VERSION", "1.0.0"),
    ]);
    let dir = repo.path();
    // Git accepts more than one word for true.
    git(dir, &["config", "core.ignorecase", "yes"]);
    let refs = git(dir, &["for-each-ref"]);
    for args in [&["bump", "--dry-run"][..], &["bump"]] {
        let output = std_command(dir, args);
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        let message = "the root and the package 'one' would get the tags 'v1.1.0' and 'V1.1.0'";
        assert!(text(&output.stderr).contains(message), "{output:?}");
        assert_eq!(git(dir, &["for-each-ref"]), refs);
    }
}

/// The advice for a directory would not help: the other tag stays.
#[test]
fn existing_tag_is_named_before_its_directory() {
    let repo = repository(&[
        (".git-std.toml", "[versioning]\ntag_prefix = 'web/v'"),
        ("VERSION", "1.0.0"),
    ]);
    let dir = repo.path();
    git(dir, &["config", "core.ignorecase", "true"]);
    git(dir, &["tag", "Web/v1.1.0", "HEAD~"]);
    let output = std_command(dir, &["bump"]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let message = "tag 'web/v1.1.0' cannot be created: the tag 'Web/v1.1.0' exists";
    assert!(text(&output.stderr).contains(message), "{output:?}");
}

#[test]
fn planned_case_allowed() {
    for option in ["--no-tag", "--no-commit"] {
        succeeds(pair("1.0.0").path(), &["bump", option]);
    }
}

#[test]
fn case_sensitive_plan() {
    let repo = pair("1.0.0");
    git(repo.path(), &["config", "core.ignorecase", "false"]);
    succeeds(repo.path(), &["bump", "--dry-run"]);
}

#[test]
fn different_versions_plan() {
    succeeds(pair("2.0.0").path(), &["bump", "--dry-run"]);
}

#[test]
fn existing_case_loose_and_packed() {
    for packed in [false, true] {
        let repo = repository(&[
            (
                ".git-std.toml",
                "monorepo = true\n[[packages]]\nname = 'Web'\npath = 'a'",
            ),
            ("a/VERSION", "1.0.0"),
        ]);
        let dir = repo.path();
        git(dir, &["config", "core.ignorecase", "true"]);
        git(dir, &["tag", "Web@1.0.0", "HEAD~"]);
        git(dir, &["commit", "--amend", "-m", "fix: change"]);
        git(dir, &["tag", "web@1.0.1", "HEAD~"]);
        if packed {
            git(dir, &["pack-refs", "--all"]);
        }
        let refs = git(dir, &["for-each-ref"]);
        let output = std_command(dir, &["bump"]);
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        assert_eq!(
            text(&output.stderr),
            "error: tag 'Web@1.0.1' cannot be created: the tag 'web@1.0.1' exists, and this file system ignores letter case (change the name of the package, versioning.tag_template or versioning.tag_prefix)\n"
        );
        assert_eq!(git(dir, &["for-each-ref"]), refs);
        assert_eq!(git(dir, &["status", "--porcelain"]), "");
    }
}

#[test]
fn project_case_version() {
    let repo = repository(&[("VERSION", "1.0.0")]);
    let dir = repo.path();
    git(dir, &["config", "core.ignorecase", "true"]);
    git(dir, &["commit", "--amend", "-m", "fix: change"]);
    git(dir, &["tag", "V1.0.1", "HEAD~"]);
    let refs = git(dir, &["for-each-ref"]);
    for args in [
        &["bump"][..],
        &["version", "--next"],
        &["version", "--label"],
    ] {
        let output = std_command(dir, args);
        assert_eq!(
            output.status.code(),
            Some(if args[0] == "bump" { 2 } else { 1 }),
            "{output:?}"
        );
        assert!(
            text(&output.stderr)
                .contains("tag 'v1.0.1' cannot be created: the tag 'V1.0.1' exists")
        );
        assert_eq!(git(dir, &["for-each-ref"]), refs);
    }
}

#[test]
fn reftable_allows_case_distinct_tags() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let output = std::process::Command::new("git")
        .current_dir(path)
        .args(["init", "--ref-format=reftable", "-b", "main"])
        .envs(NO_USER_CONFIG)
        .output()
        .unwrap();
    if !output.status.success() {
        return;
    }
    git(path, &["config", "user.name", "Test"]);
    git(path, &["config", "user.email", "test@test.com"]);
    git(path, &["config", "core.ignorecase", "true"]);
    std::fs::write(path.join(".git-std.toml"), CONFIG).unwrap();
    for package in ["a", "m"] {
        std::fs::create_dir(path.join(package)).unwrap();
        std::fs::write(path.join(package).join("VERSION"), "1.0.0").unwrap();
    }
    git(path, &["add", "."]);
    git(path, &["commit", "-m", "feat: initialize"]);
    succeeds(path, &["bump", "--dry-run"]);
}

#[test]
fn case_sensitive_rename_keeps_command() {
    let repo = repository_without_tag_of_a(&[
        (".git-std.toml", "monorepo = true"),
        ("deno.json", r#"{"workspace":["packages/web"]}"#),
        (
            "packages/web/deno.json",
            r#"{"name":"Web","version":"1.4.2"}"#,
        ),
    ]);
    let dir = repo.path();
    git(dir, &["config", "core.ignorecase", "false"]);
    git(dir, &["tag", "web@1.4.2", "HEAD~"]);
    git(dir, &["pack-refs", "--all"]);
    let output = std_command(dir, &["bump"]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let commit = git(dir, &["rev-parse", "HEAD~"]);
    assert!(text(&output.stderr).contains(&format!("git tag Web@1.4.2 {}", commit.trim())));
    assert!(!text(&output.stderr).contains("On this file system"));
}

fn existing_case_allowed(ignorecase: &str, option: &str) {
    let repo = repository(&[
        (
            ".git-std.toml",
            "monorepo=true\n[[packages]]\nname='Web'\npath='a'",
        ),
        ("a/VERSION", "1.0.0"),
    ]);
    let dir = repo.path();
    git(dir, &["config", "core.ignorecase", ignorecase]);
    git(dir, &["tag", "Web@1.0.0", "HEAD~"]);
    git(dir, &["tag", "web@1.0.1", "HEAD~"]);
    git(dir, &["commit", "--amend", "-m", "fix: change"]);
    succeeds(dir, &["bump", option]);
}

#[test]
fn existing_case_sensitive_plan() {
    existing_case_allowed("false", "--dry-run");
}

#[test]
fn existing_case_without_tag() {
    existing_case_allowed("true", "--no-tag");
}

#[test]
fn only_case_rename_gets_sentence() {
    let repo = repository_without_tag_of_a(&[
        (".git-std.toml", "monorepo = true"),
        (
            "deno.json",
            r#"{"workspace":["packages/web","packages/api","packages/app"]}"#,
        ),
        (
            "packages/web/deno.json",
            r#"{"name":"Web","version":"1.4.2"}"#,
        ),
        (
            "packages/api/deno.json",
            r#"{"name":"service","version":"2.0.0"}"#,
        ),
        (
            "packages/app/deno.json",
            r#"{"name":"App","version":"3.0.0"}"#,
        ),
    ]);
    let dir = repo.path();
    git(dir, &["config", "core.ignorecase", "true"]);
    git(dir, &["tag", "web@1.4.2", "HEAD~"]);
    git(dir, &["tag", "api@2.0.0", "HEAD~"]);
    git(dir, &["tag", "app@3.0.0", "HEAD~"]);
    let output = std_command(dir, &["bump"]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let error = text(&output.stderr);
    assert!(error.contains("git tag service@2.0.0"), "{error}");
    assert_eq!(error.matches("On this file system").count(), 2, "{error}");
}

#[test]
fn non_adjacent_case_collision() {
    let config = CONFIG.replace(
        "[[packages]]\nname = 'web'",
        "[[packages]]\nname = 'other'\npath = 'n'\n[[packages]]\nname = 'web'",
    );
    let repo = repository(&[
        (".git-std.toml", &config),
        ("a/VERSION", "1.0.0"),
        ("m/VERSION", "1.0.0"),
        ("n/VERSION", "1.0.0"),
    ]);
    let dir = repo.path();
    git(dir, &["config", "core.ignorecase", "true"]);
    std::fs::write(dir.join("n/change"), "new").unwrap();
    git(dir, &["add", "."]);
    git(dir, &["commit", "-m", "feat: change other"]);
    let output = std_command(dir, &["bump", "--dry-run"]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(text(&output.stderr).contains(COLLISION));
}
