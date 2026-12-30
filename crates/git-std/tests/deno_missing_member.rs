mod version_file_support;
use version_file_support::{git, repository, std_command, succeeds, text};

const CONFIG: &str = "monorepo=true\n";
const LIST: &str = r#"{"workspace":["./packages/web","./apps/web"]}"#;

fn moved(member: &str) -> tempfile::TempDir {
    let repo = repository(&[
        (".git-std.toml", CONFIG),
        ("deno.json", LIST),
        ("packages/web/deno.json", member),
    ]);
    let path = repo.path();
    git(path, &["tag", "web@1.4.2"]);
    std::fs::create_dir(path.join("apps")).unwrap();
    git(path, &["mv", "packages/web", "apps/web"]);
    git(path, &["commit", "-m", "fix: move web"]);
    repo
}

#[test]
fn moved_member_plans_patch() {
    let repo = moved(r#"{"version":"1.4.2"}"#);
    let output = succeeds(repo.path(), &["bump", "--dry-run"]);
    assert!(
        text(&output.stderr).contains("web: 1.4.2 → 1.4.3"),
        "{output:?}"
    );
    let output = succeeds(repo.path(), &["version", "--next"]);
    assert_eq!(text(&output.stdout).trim(), "1.1.0", "{output:?}");
}

#[test]
fn named_member_with_missing_entry_requires_renamed_tag() {
    let repo = repository(&[
        (".git-std.toml", CONFIG),
        ("deno.json", r#"{"workspace":["./old/web","./apps/web"]}"#),
        (
            "apps/web/deno.json",
            "{// comment\n\"name\":\"@s/web\",\"version\":\"1.4.2\"}",
        ),
    ]);
    git(repo.path(), &["tag", "web@1.4.2", "v1.0.0"]);
    std::fs::write(repo.path().join("apps/web/change"), "change").unwrap();
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "-m", "fix: change web"]);
    let output = std_command(repo.path(), &["bump", "--dry-run"]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let error = text(&output.stderr);
    assert!(error.contains("'@s/web' (tag 'web@1.4.2')"), "{error}");
    let commit = git(repo.path(), &["rev-parse", "web@1.4.2"]);
    assert!(
        error.contains(&format!("git tag @s/web@1.4.2 {}", commit.trim())),
        "{error}"
    );
}

#[test]
fn only_missing_member_stops_bump() {
    let repo = repository(&[
        (".git-std.toml", CONFIG),
        ("deno.json", r#"{"workspace":["missing"]}"#),
    ]);
    let output = std_command(repo.path(), &["bump", "--dry-run"]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(
        text(&output.stderr)
            .contains("no packages found: the workspace list in deno.json gives no package"),
        "{output:?}"
    );
}

#[test]
fn file_member_is_ignored() {
    let repo = repository(&[
        (".git-std.toml", CONFIG),
        ("deno.json", r#"{"workspace":["README.md","apps/web"]}"#),
        ("README.md", ""),
        ("apps/web/deno.json", "{}"),
    ]);
    let output = succeeds(repo.path(), &["--context"]);
    let rendered = text(&output.stdout);
    assert!(!rendered.contains("README.md"), "{rendered}");
}

#[cfg(unix)]
#[test]
fn linked_directory_is_a_member() {
    let repo = repository(&[
        (".git-std.toml", CONFIG),
        ("deno.json", r#"{"workspace":["alias"]}"#),
        ("docs/README.md", ""),
    ]);
    std::os::unix::fs::symlink("docs", repo.path().join("alias")).unwrap();
    git(repo.path(), &["add", "alias"]);
    git(repo.path(), &["commit", "-m", "chore: link docs"]);
    let output = succeeds(repo.path(), &["--context"]);
    assert!(
        text(&output.stdout)
            .lines()
            .any(|line| line.trim() == "Other:    alias"),
        "{output:?}"
    );
}

fn release(entries: &str, version: &str) -> tempfile::TempDir {
    let root = format!("{{\"workspace\":{entries},\"version\":\"1.0.1\"}}");
    let member = format!("{{\"version\":\"{version}\"}}");
    let repo = repository(&[
        (".git-std.toml", CONFIG),
        ("deno.json", &root),
        ("apps/web/deno.json", &member),
    ]);
    git(
        repo.path(),
        &[
            "commit",
            "--allow-empty",
            "-m",
            "chore(release): v1.0.1, web@1.4.3",
        ],
    );
    repo
}

#[test]
fn tag_checks_existing_member_version() {
    let repo = release(r#"["./packages/web","./apps/web"]"#, "9.9.9");
    let output = std_command(repo.path(), &["tag", "HEAD", "--dry-run"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(
        text(&output.stderr)
            .contains("version mismatch in apps/web/deno.json: expected 1.4.3, found 9.9.9"),
        "{output:?}"
    );
}

#[test]
fn tag_ignores_missing_members_files_and_patterns() {
    for entry in ["./old/thing", "./deno.json", "gone/*", "!gone"] {
        let repo = release(&format!(r#"["{entry}","./apps/web"]"#), "1.4.3");
        let output = succeeds(repo.path(), &["tag", "HEAD", "--dry-run"]);
        let planned = text(&output.stderr);
        assert_eq!(planned.matches("Would create").count(), 2, "{planned}");
        assert!(planned.contains("Would create web@1.4.3"), "{planned}");
    }
}

#[test]
fn tag_does_not_know_missing_members_and_patterns() {
    for (entry, name) in [
        ("./old/thing", "thing"),
        ("gone/*", "*"),
        ("!gone", "!gone"),
    ] {
        let list = format!(r#"{{"workspace":["{entry}","./apps/web"],"version":"1.0.1"}}"#);
        let repo = repository(&[
            (".git-std.toml", CONFIG),
            ("deno.json", &list),
            ("apps/web/deno.json", "{}"),
        ]);
        let release = format!("chore(release): v1.0.1, {name}@0.1.0");
        git(repo.path(), &["commit", "--allow-empty", "-m", &release]);
        let output = std_command(repo.path(), &["tag", "HEAD", "--dry-run"]);
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        let error = text(&output.stderr);
        assert!(
            error.contains("unknown release package"),
            "{entry}: {error}"
        );
    }
}

#[cfg(unix)]
#[test]
fn tag_accepts_linked_directory_in_the_repository_only() {
    for (target, code) in [("docs", 0), ("..", 1)] {
        let repo = repository(&[
            (".git-std.toml", CONFIG),
            ("deno.json", r#"{"workspace":["alias"],"version":"1.0.1"}"#),
            ("docs/README.md", ""),
        ]);
        let path = repo.path();
        std::os::unix::fs::symlink(target, path.join("alias")).unwrap();
        git(path, &["add", "alias"]);
        let release = "chore(release): v1.0.1, alias@0.1.0";
        git(path, &["commit", "-m", release]);
        let output = std_command(path, &["tag", "HEAD", "--dry-run"]);
        assert_eq!(output.status.code(), Some(code), "{output:?}");
        let expected = match code {
            0 => "Would create alias@0.1.0",
            _ => "unknown release package",
        };
        assert!(text(&output.stderr).contains(expected), "{output:?}");
    }
}

#[test]
fn tag_accepts_directory_without_manifest() {
    let repo = repository(&[
        (".git-std.toml", CONFIG),
        ("deno.json", r#"{"workspace":["./docs"],"version":"1.0.0"}"#),
        ("docs/README.md", ""),
    ]);
    std::fs::write(repo.path().join("docs/README.md"), "change").unwrap();
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "-m", "fix: change docs"]);
    succeeds(repo.path(), &["bump", "--no-tag"]);
    let output = succeeds(repo.path(), &["tag", "HEAD", "--dry-run"]);
    assert!(
        text(&output.stderr).contains("Would create docs@0.1.0"),
        "{output:?}"
    );
}

#[test]
fn tag_accepts_submodule_member() {
    let source = repository(&[("README.md", "")]);
    let repo = repository(&[
        (".git-std.toml", CONFIG),
        ("deno.json", r#"{"workspace":["./sub"],"version":"1.0.1"}"#),
    ]);
    let path = repo.path();
    git(
        path,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            source.path().to_str().unwrap(),
            "sub",
        ],
    );
    git(path, &["commit", "-m", "fix: add submodule"]);
    git(
        path,
        &[
            "commit",
            "--allow-empty",
            "-m",
            "chore(release): v1.0.1, sub@0.1.0",
        ],
    );
    let output = succeeds(path, &["tag", "HEAD", "--dry-run"]);
    assert!(
        text(&output.stderr).contains("Would create sub@0.1.0"),
        "{output:?}"
    );
}
