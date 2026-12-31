//! Ignored release files are updated without staging them.

mod version_file_support;
use std::path::Path;
use version_file_support::*;

const JSON: &str = r#"{"name":"a","version":"1.0.0"}"#;
const ENTRY: &str = "[[version_files]]\npath = \"dist/version.txt\"\nregex = 'version (.*)'\n";
const MONOREPO: &str = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"a\"\n";

fn patch_repo(files: &[(&str, &str)]) -> tempfile::TempDir {
    let repo = repository(files);
    git(repo.path(), &["commit", "--amend", "-m", "fix: change"]);
    repo
}

fn assert_release(dir: &Path, included: &[&str], ignored: &str) {
    succeeds(dir, &["bump"]);
    let names = git(dir, &["show", "--format=", "--name-only", "HEAD"]);
    for name in included {
        assert!(names.lines().any(|line| line == *name), "{names}");
    }
    assert!(!names.lines().any(|line| line == ignored), "{names}");
    assert!(
        std::fs::read_to_string(dir.join(ignored))
            .unwrap()
            .contains("1.0.1")
    );
    assert_eq!(git(dir, &["status", "--porcelain"]), "");
    assert_eq!(
        git(dir, &["rev-parse", "v1.0.1^{}"]),
        git(dir, &["rev-parse", "HEAD"])
    );
}

#[test]
fn ignored_manifest_is_updated() {
    let repo = patch_repo(&[
        ("VERSION", "1.0.0\n"),
        (".gitignore", "package.json\n"),
        ("package.json", JSON),
    ]);
    assert_release(repo.path(), &["VERSION", "CHANGELOG.md"], "package.json");
    succeeds(repo.path(), &["tag", "HEAD", "--dry-run"]);
}

#[test]
fn ignored_entry_is_updated() {
    let repo = patch_repo(&[
        ("VERSION", "1.0.0\n"),
        (".gitignore", "dist/\n"),
        ("dist/version.txt", "version 1.0.0\n"),
        (".git-std.toml", ENTRY),
    ]);
    assert_release(
        repo.path(),
        &["VERSION", "CHANGELOG.md"],
        "dist/version.txt",
    );
    succeeds(repo.path(), &["tag", "HEAD", "--dry-run"]);
}

#[test]
fn ignored_changelog_is_updated() {
    let repo = patch_repo(&[("VERSION", "1.0.0\n"), (".gitignore", "CHANGELOG.md\n")]);
    assert_release(repo.path(), &["VERSION"], "CHANGELOG.md");
    succeeds(repo.path(), &["tag", "HEAD", "--dry-run"]);
}

#[test]
fn ignored_package_manifest_is_updated() {
    let repo = patch_repo(&[
        ("VERSION", "1.0.0\n"),
        ("a/VERSION", "1.0.0\n"),
        (".gitignore", "a/package.json\n"),
        ("a/package.json", JSON),
        (".git-std.toml", MONOREPO),
    ]);
    assert_release(
        repo.path(),
        &["VERSION", "CHANGELOG.md", "a/VERSION", "a/CHANGELOG.md"],
        "a/package.json",
    );
    succeeds(repo.path(), &["tag", "HEAD", "--dry-run"]);
}

#[test]
fn ignored_package_entry_with_parent_component_is_updated() {
    let config = format!(
        "{MONOREPO}version_files = [{{ path = \"../dist/version.txt\", regex = 'version (.*)' }}]\n"
    );
    let repo = patch_repo(&[
        ("VERSION", "1.0.0\n"),
        ("a/VERSION", "1.0.0\n"),
        (".gitignore", "dist/\n"),
        ("dist/version.txt", "version 1.0.0\n"),
        (".git-std.toml", &config),
    ]);
    assert_release(
        repo.path(),
        &["VERSION", "CHANGELOG.md", "a/VERSION", "a/CHANGELOG.md"],
        "dist/version.txt",
    );
    // Tag validation refuses parent components in configured source paths.
    let output = std_command(repo.path(), &["tag", "HEAD", "--dry-run"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(text(&output.stderr).contains("unsafe release source path: ../dist/version.txt"));
}

#[test]
fn ignored_files_are_updated_without_commit() {
    for (file, content, config) in [
        ("package.json", JSON, ""),
        ("dist/version.txt", "version 1.0.0\n", ENTRY),
    ] {
        let repo = patch_repo(&[
            ("VERSION", "1.0.0\n"),
            (".gitignore", file),
            (file, content),
            (".git-std.toml", config),
        ]);
        let dir = repo.path();
        let head = git(dir, &["rev-parse", "HEAD"]);
        succeeds(dir, &["bump", "--no-commit"]);
        assert!(
            std::fs::read_to_string(dir.join(file))
                .unwrap()
                .contains("1.0.1")
        );
        assert_eq!(git(dir, &["rev-parse", "HEAD"]), head);
    }
}

#[test]
fn tracked_manifest_matching_ignore_is_committed() {
    let repo = patch_repo(&[
        ("VERSION", "1.0.0\n"),
        ("package.json", JSON),
        (".gitignore", "dist/\n"),
        ("dist/version.txt", "version 1.0.0\n"),
        (".git-std.toml", ENTRY),
    ]);
    let dir = repo.path();
    std::fs::write(dir.join(".gitignore"), "dist/\npackage.json\n").unwrap();
    git(dir, &["add", ".gitignore"]);
    git(dir, &["commit", "-m", "chore: ignore manifest"]);
    assert_release(
        dir,
        &["VERSION", "package.json", "CHANGELOG.md"],
        "dist/version.txt",
    );
    succeeds(repo.path(), &["tag", "HEAD", "--dry-run"]);
}

#[test]
fn tracked_file_in_ignored_directory_is_committed() {
    let repo = patch_repo(&[
        ("VERSION", "1.0.0\n"),
        ("dist/version.txt", "version 1.0.0\n"),
        (".git-std.toml", ENTRY),
    ]);
    let dir = repo.path();
    std::fs::write(dir.join(".gitignore"), "dist/\nCHANGELOG.md\n").unwrap();
    git(dir, &["add", ".gitignore"]);
    git(dir, &["commit", "-m", "chore: ignore dist"]);
    assert_release(dir, &["VERSION", "dist/version.txt"], "CHANGELOG.md");
}

/// Git tracks each file, and a pattern in `.gitignore` matches its name.
#[cfg(unix)]
#[test]
fn tracked_file_with_a_special_name_is_committed() {
    for name in [":x.txt", ":(top)x.txt", "e\u{301}.txt"] {
        let config = ENTRY.replace("dist/version.txt", name);
        let repo = patch_repo(&[
            ("VERSION", "1.0.0\n"),
            (name, "version 1.0.0\n"),
            (".git-std.toml", &config),
        ]);
        let dir = repo.path();
        git(dir, &["config", "core.precomposeunicode", "true"]);
        std::fs::write(dir.join(".gitignore"), "*.txt\n").unwrap();
        git(dir, &["add", ".gitignore"]);
        git(dir, &["commit", "-m", "chore: ignore text files"]);
        succeeds(dir, &["bump"]);
        assert_eq!(git(dir, &["status", "--porcelain"]), "", "{name}");
        let files = git(dir, &["show", "--format=", "--name-only", "HEAD"]);
        assert_eq!(files.lines().count(), 3, "{name}: {files}");
    }
}

#[cfg(unix)]
#[test]
fn ignored_file_with_a_special_name_is_not_committed() {
    let repo = patch_repo(&[
        ("VERSION", "1.0.0\n"),
        (
            ".git-std.toml",
            &ENTRY.replace("dist/version.txt", ":x.txt"),
        ),
        (".gitignore", ":x.txt\n"),
    ]);
    let dir = repo.path();
    std::fs::write(dir.join(":x.txt"), "version 1.0.0\n").unwrap();
    succeeds(dir, &["bump"]);
    let files = git(dir, &["show", "--format=", "--name-only", "HEAD"]);
    assert!(!files.contains(":x.txt"), "{files}");
    let content = std::fs::read_to_string(dir.join(":x.txt")).unwrap();
    assert_eq!(content, "version 1.0.1\n");
}

#[test]
fn tracked_package_entry_in_ignored_directory_is_committed() {
    let config = format!(
        "{MONOREPO}version_files = [{{ path = \"../dist/version.txt\", regex = 'version (.*)' }}]\n"
    );
    let repo = patch_repo(&[
        ("VERSION", "1.0.0\n"),
        ("a/VERSION", "1.0.0\n"),
        ("dist/version.txt", "version 1.0.0\n"),
        (".git-std.toml", &config),
    ]);
    let dir = repo.path();
    std::fs::write(dir.join(".gitignore"), "dist/\n").unwrap();
    git(dir, &["add", ".gitignore"]);
    git(dir, &["commit", "-m", "chore: ignore dist"]);
    succeeds(dir, &["bump"]);
    let files = git(dir, &["show", "--format=", "--name-only", "HEAD"]);
    assert!(
        files.lines().any(|file| file == "dist/version.txt"),
        "{files}"
    );
    assert_eq!(git(dir, &["status", "--porcelain"]), "");
}

#[test]
fn ignored_plain_version_file_is_written_only_by_an_entry() {
    let entry = "[[version_files]]\npath = \"VERSION\"\nregex = '(.+)'\n";
    for (config, expected) in [("", "1.0.0\n"), (entry, "1.0.1\n")] {
        let repo = patch_repo(&[
            ("package.json", JSON),
            (".gitignore", "VERSION\n"),
            ("VERSION", "1.0.0\n"),
            (".git-std.toml", config),
        ]);
        let dir = repo.path();
        succeeds(dir, &["bump"]);
        let version = std::fs::read_to_string(dir.join("VERSION")).unwrap();
        assert_eq!(version, expected, "{config}");
        assert_eq!(git(dir, &["status", "--porcelain"]), "");
    }
}

#[cfg(unix)]
#[test]
fn ignored_manifest_link_stops_bump() {
    let repo = patch_repo(&[
        ("VERSION", "1.0.0\n"),
        (".gitignore", "package.json\n"),
        ("target.json", JSON),
    ]);
    let dir = repo.path();
    std::os::unix::fs::symlink("target.json", dir.join("package.json")).unwrap();
    let output = std_command(dir, &["bump"]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(text(&output.stderr).contains("cannot update package.json: symbolic link"));
    assert_eq!(
        std::fs::read_to_string(dir.join("target.json")).unwrap(),
        JSON
    );
}

#[test]
fn all_release_files_ignored() {
    let repo = patch_repo(&[(".gitignore", "package.json\n"), ("package.json", JSON)]);
    let dir = repo.path();
    let head = git(dir, &["rev-parse", "HEAD"]);
    succeeds(dir, &["bump", "--skip-changelog"]);
    assert_eq!(git(dir, &["rev-parse", "HEAD^"]), head);
    assert_eq!(git(dir, &["show", "--format=", "--name-only", "HEAD"]), "");
    assert_eq!(
        git(dir, &["log", "-1", "--format=%s"]),
        "chore(release): 1.0.1\n"
    );
    assert_eq!(
        git(dir, &["rev-parse", "v1.0.1^{}"]),
        git(dir, &["rev-parse", "HEAD"])
    );
    assert!(
        std::fs::read_to_string(dir.join("package.json"))
            .unwrap()
            .contains("1.0.1")
    );
    assert_eq!(git(dir, &["status", "--porcelain"]), "");
}
