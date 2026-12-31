mod version_file_support;
use version_file_support::*;

fn patch_repository(files: &[(&str, &str)]) -> tempfile::TempDir {
    let repo = repository(files);
    let dir = repo.path();
    git(dir, &["reset", "--hard", "HEAD~"]);
    git(dir, &["commit", "--amend", "-m", "chore: initialize"]);
    git(dir, &["tag", "-f", "v1.0.0"]);
    for path in ["a", "m"] {
        std::fs::create_dir_all(dir.join(path)).unwrap();
        std::fs::write(dir.join(path).join("change"), "new").unwrap();
    }
    git(dir, &["add", "."]);
    git(dir, &["commit", "-m", "fix: change"]);
    repo
}

fn directory_repo() -> tempfile::TempDir {
    let repo = patch_repository(&[
        (
            ".git-std.toml",
            "monorepo=true\n[versioning]\ntag_template='{name}/v{version}'\n[[packages]]\nname='web'\npath='a'",
        ),
        ("a/VERSION", "1.0.0"),
    ]);
    git(repo.path(), &["config", "core.ignorecase", "true"]);
    git(repo.path(), &["tag", "Web/v1.0.0", "HEAD~"]);
    repo
}

fn existing_directory_refused(dir: &std::path::Path, expected: &str) {
    let refs = git(dir, &["for-each-ref"]);
    for args in [&["bump"][..], &["bump", "--dry-run"]] {
        let output = std_command(dir, args);
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        assert_eq!(text(&output.stderr), expected);
        assert_eq!(git(dir, &["for-each-ref"]), refs);
        assert_eq!(git(dir, &["status", "--porcelain"]), "");
    }
}

#[test]
fn existing_directory_loose() {
    existing_directory_refused(
        directory_repo().path(),
        &message("web/v1.0.1", "Web/v1.0.1", "Web/"),
    );
}

#[test]
fn existing_directory_packed() {
    let repo = directory_repo();
    git(repo.path(), &["pack-refs", "--all"]);
    succeeds(repo.path(), &["bump"]);
    assert!(
        git(repo.path(), &["tag", "-l"])
            .lines()
            .any(|tag| tag == "web/v1.0.1")
    );
}

fn directory_pair(first: &str, second: &str, template: &str) -> tempfile::TempDir {
    let config = format!(
        "monorepo=true\n[versioning]\ntag_template='{template}'\n[[packages]]\nname='{first}'\npath='a'\n[[packages]]\nname='{second}'\npath='m'"
    );
    let repo = patch_repository(&[
        (".git-std.toml", &config),
        ("a/VERSION", "1.0.0"),
        ("m/VERSION", "2.0.0"),
    ]);
    git(repo.path(), &["config", "core.ignorecase", "true"]);
    repo
}

#[test]
fn planned_directories() {
    let repo = directory_pair("Web", "web", "{name}/v{version}");
    let output = std_command(repo.path(), &["bump", "--dry-run"]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert_eq!(
        text(&output.stderr),
        "error: the package 'Web' and the package 'web' would get the tags 'Web/v1.0.1' and 'web/v2.0.1', whose directories 'Web/' and 'web/' are one directory on a file system that ignores letter case (change the name of a package, versioning.tag_template or versioning.tag_prefix)\n"
    );
}

#[test]
fn scoped_directories() {
    let repo = directory_pair("@Acme/x", "@acme/y", "{name}@{version}");
    let output = std_command(repo.path(), &["bump", "--dry-run"]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(
        text(&output.stderr).contains("whose directories '@Acme/' and '@acme/' are one directory")
    );
}

#[test]
fn directory_without_tag() {
    succeeds(directory_repo().path(), &["bump", "--no-tag"]);
}

#[test]
fn case_sensitive_directory_plan() {
    let repo = directory_pair("Web", "web", "{name}/v{version}");
    git(repo.path(), &["config", "core.ignorecase", "false"]);
    succeeds(repo.path(), &["bump", "--dry-run"]);
}

#[test]
fn distinct_directories_plan() {
    succeeds(
        directory_pair("web", "api", "{name}/v{version}").path(),
        &["bump", "--dry-run"],
    );
}

#[test]
fn same_directory_different_versions_plan() {
    let repo = directory_repo();
    git(repo.path(), &["tag", "-d", "Web/v1.0.0"]);
    git(repo.path(), &["tag", "web/v1.0.0", "HEAD~"]);
    succeeds(repo.path(), &["bump", "--dry-run"]);
}

fn message(name: &str, stored: &str, directory: &str) -> String {
    format!(
        "error: tag '{name}' cannot be created: Git would store it as '{stored}', because the directory '{directory}' is in refs/tags and this file system ignores letter case (run \"git pack-refs --all\"; if the directory is still there, it holds no tag and can be removed)\n"
    )
}

fn fix(dir: &std::path::Path, content: &str) {
    std::fs::write(dir.join("a/change"), content).unwrap();
    git(dir, &["add", "."]);
    git(dir, &["commit", "-m", "fix: change"]);
}

#[test]
fn packed_history_allows_two_releases() {
    let repo = directory_repo();
    let dir = repo.path();
    git(dir, &["pack-refs", "--all"]);
    git(dir, &["tag", "web/v1.1.0"]);
    git(dir, &["pack-refs", "--all"]);
    for (content, name) in [("second", "web/v1.1.1"), ("third", "web/v1.1.2")] {
        fix(dir, content);
        succeeds(dir, &["bump"]);
        assert!(git(dir, &["tag", "-l"]).lines().any(|tag| tag == name));
    }
}

#[test]
fn empty_directory_refused() {
    let repo = directory_repo();
    let dir = repo.path();
    git(dir, &["pack-refs", "--all"]);
    git(dir, &["tag", "-d", "Web/v1.0.0"]);
    let empty = dir.join(".git/refs/tags/Web");
    std::fs::create_dir_all(&empty).unwrap();
    existing_directory_refused(dir, &message("web/v1.0.1", "Web/v1.0.1", "Web/"));
    std::fs::remove_dir(empty).unwrap();
    succeeds(dir, &["bump"]);
}

#[test]
fn linked_worktree_directory_refused() {
    let repo = directory_repo();
    let linked = tempfile::tempdir().unwrap();
    git(
        repo.path(),
        &[
            "worktree",
            "add",
            "--detach",
            linked.path().to_str().unwrap(),
        ],
    );
    let output = std_command(linked.path(), &["bump", "--dry-run"]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert_eq!(
        text(&output.stderr),
        message("web/v1.0.1", "Web/v1.0.1", "Web/")
    );
}

#[test]
fn nested_directory_refused() {
    let repo = patch_repository(&[
        (
            ".git-std.toml",
            "monorepo=true\n[versioning]\ntag_template='rel/{name}/v{version}'\n[[packages]]\nname='web'\npath='a'",
        ),
        ("a/VERSION", "1.0.0"),
    ]);
    let dir = repo.path();
    git(dir, &["config", "core.ignorecase", "true"]);
    git(dir, &["tag", "Rel/Web/v1.0.0", "HEAD~"]);
    existing_directory_refused(dir, &message("rel/web/v1.0.1", "Rel/web/v1.0.1", "Rel/"));

    git(dir, &["tag", "-d", "Rel/Web/v1.0.0"]);
    git(dir, &["tag", "rel/Web/v1.0.0", "HEAD~"]);
    existing_directory_refused(
        dir,
        &message("rel/web/v1.0.1", "rel/Web/v1.0.1", "rel/Web/"),
    );
}
