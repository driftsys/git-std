//! The stable branch must be able to commit its configuration.

mod version_file_support;
use std::path::Path;
use version_file_support::*;

fn stops(dir: &Path, cause: &str) {
    let refs = git(dir, &["for-each-ref"]);
    let config = std::fs::read(dir.join(".git-std.toml")).ok();
    for args in [
        &["bump", "--stable"][..],
        &["bump", "--stable", "--dry-run"],
        &["bump", "--stable", "release-1"],
        &["bump", "--stable", "--minor"],
    ] {
        let output = std_command(dir, args);
        assert_eq!(output.status.code(), Some(2), "{args:?}: {output:?}");
        assert_eq!(
            text(&output.stderr).trim(),
            format!("error: cannot update .git-std.toml: {cause}")
        );
        assert_eq!(git(dir, &["branch", "--show-current"]), "main\n");
        assert_eq!(git(dir, &["for-each-ref"]), refs);
        assert_eq!(git(dir, &["status", "--porcelain"]), "");
        assert_eq!(std::fs::read(dir.join(".git-std.toml")).ok(), config);
    }
}

#[cfg(unix)]
fn linked(config: &str) -> tempfile::TempDir {
    let repo = repository(&[("conf/std.toml", config), ("VERSION", "1.0.0\n")]);
    let dir = repo.path();
    std::os::unix::fs::symlink("conf/std.toml", dir.join(".git-std.toml")).unwrap();
    git(dir, &["add", ".git-std.toml"]);
    git(dir, &["commit", "-m", "chore: link config"]);
    repo
}

#[cfg(unix)]
#[test]
fn linked_config_stops_stable() {
    let repo = linked("scheme = \"semver\"\n");
    stops(repo.path(), "symbolic link");
    assert_eq!(
        std::fs::read_to_string(repo.path().join("conf/std.toml")).unwrap(),
        "scheme = \"semver\"\n"
    );
}

#[cfg(unix)]
#[test]
fn linked_patch_config_stops_stable() {
    let repo = linked("scheme = \"patch\"\n");
    stops(repo.path(), "symbolic link");
    assert_eq!(
        std::fs::read_to_string(repo.path().join("conf/std.toml")).unwrap(),
        "scheme = \"patch\"\n"
    );
}

#[test]
fn ignored_config_stops_stable() {
    let repo = repository(&[
        (".gitignore", ".git-std.toml\n"),
        (".git-std.toml", ""),
        ("VERSION", "1.0.0\n"),
    ]);
    stops(repo.path(), "Git ignores the file");
}

/// The file in the root counts, not one beside the current directory.
fn stops_in_subdirectory(repo: &Path, cause: &str) {
    let refs = git(repo, &["for-each-ref"]);
    let output = std_command(&repo.join("a"), &["bump", "--stable"]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(text(&output.stderr).contains(cause), "{output:?}");
    assert_eq!(git(repo, &["for-each-ref"]), refs);
}

#[test]
fn ignored_config_stops_stable_in_subdirectory() {
    let repo = repository(&[
        // This pattern does not match `a/.git-std.toml`.
        (".gitignore", "/.git-std.toml\n"),
        (".git-std.toml", ""),
        ("VERSION", "1.0.0\n"),
    ]);
    stops_in_subdirectory(repo.path(), "Git ignores the file");
}

#[cfg(unix)]
#[test]
fn linked_config_stops_stable_in_subdirectory() {
    stops_in_subdirectory(linked("").path(), "symbolic link");
}

#[cfg(unix)]
#[test]
fn ignored_link_is_named_as_link() {
    let repo = repository(&[(".gitignore", ".git-std.toml\n"), ("conf.toml", "")]);
    std::os::unix::fs::symlink("conf.toml", repo.path().join(".git-std.toml")).unwrap();
    stops(repo.path(), "symbolic link");
}

#[test]
fn absent_ignored_config_stops_stable() {
    let repo = repository(&[(".gitignore", ".git-std.toml\n"), ("VERSION", "1.0.0\n")]);
    stops(repo.path(), "Git ignores the file");
}

#[test]
fn tracked_config_matching_ignore_is_committed() {
    let repo = repository(&[(".git-std.toml", ""), ("VERSION", "1.0.0\n")]);
    let dir = repo.path();
    std::fs::write(dir.join(".gitignore"), ".git-std.toml\n").unwrap();
    git(dir, &["add", ".gitignore"]);
    git(dir, &["commit", "-m", "chore: ignore config"]);
    succeeds(dir, &["bump", "--stable"]);
    assert!(git(dir, &["show", "stable-v1.0:.git-std.toml"]).contains("scheme = \"patch\""));
}

#[cfg(unix)]
#[test]
fn linked_config_allows_regular_bump() {
    let repo = linked("");
    succeeds(repo.path(), &["bump", "--dry-run"]);
}
