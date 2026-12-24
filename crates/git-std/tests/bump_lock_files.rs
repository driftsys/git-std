//! Lock files that `git std bump` syncs and releases for a single version.

use std::path::Path;

const MANIFEST: &str = "[package]\nname = \"one\"\nversion = \"1.0.0\"\nedition = \"2021\"\n";
const LOCK: &str = "version = 4\n\n[[package]]\nname = \"one\"\nversion = \"1.0.0\"\n";

/// A configuration in which the bump also writes `VERSION`.
const CUSTOM_FILE: &str = "[[version_files]]\npath = \"VERSION\"\nregex = '(\\d+\\.\\d+\\.\\d+)'\n";

fn command(path: &Path, program: impl AsRef<std::ffi::OsStr>, args: &[&str]) -> (String, String) {
    let output = std::process::Command::new(program)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_STD_NO_UPDATE_CHECK", "1")
        .env("CARGO_NET_OFFLINE", "true")
        .current_dir(path)
        .output()
        .unwrap();
    assert!(output.status.success(), "{args:?}: {output:?}");
    let text = |bytes| String::from_utf8(bytes).unwrap();
    (text(output.stdout), text(output.stderr))
}

fn git(path: &Path, args: &[&str]) -> String {
    command(path, "git", args).0
}

fn bump(path: &Path, args: &[&str]) -> (String, String) {
    let binary = assert_cmd::cargo::cargo_bin("git-std");
    command(path, binary, &[&["bump"], args].concat())
}

/// A repository with release 1.0.0 and one new feature.
fn repository(files: &[(&str, &str)]) -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    let path = repo.path();
    git(path, &["init", "--quiet"]);
    git(path, &["config", "user.name", "Test"]);
    git(path, &["config", "user.email", "test@test.com"]);
    for (name, content) in [("Cargo.toml", MANIFEST), ("src/lib.rs", "")]
        .iter()
        .chain(files)
    {
        let file = path.join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, content).unwrap();
    }
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", "chore: initialize"]);
    git(path, &["tag", "v1.0.0"]);
    git(
        path,
        &["commit", "--quiet", "--allow-empty", "-m", "feat: add"],
    );
    repo
}

#[test]
fn an_ignored_lock_file_is_synced_but_not_released() {
    let repo = repository(&[(".gitignore", "Cargo.lock\n"), ("Cargo.lock", LOCK)]);
    let path = repo.path();

    for arguments in [
        &["--format", "json", "--dry-run"][..],
        &["--format", "json"],
    ] {
        let (stdout, stderr) = bump(path, arguments);
        let is_applied = arguments.len() == 2;
        assert_eq!(stderr.contains("Cargo.lock"), is_applied, "{stderr}");
        let result: serde_json::Value = serde_json::from_str(&stdout).unwrap();
        assert_eq!(
            result["synced_locks"],
            serde_json::json!([]),
            "{arguments:?}"
        );
    }

    let lock = std::fs::read_to_string(path.join("Cargo.lock")).unwrap();
    assert!(lock.contains("version = \"1.1.0\""), "{lock}");
    assert_eq!(git(path, &["ls-files", "Cargo.lock"]), "");
    assert_eq!(git(path, &["tag", "--list"]), "v1.0.0\nv1.1.0\n");
    assert_eq!(git(path, &["status", "--porcelain"]), "");
}

/// Git keeps a tracked file, also when a pattern in `.gitignore` matches it.
#[test]
fn a_tracked_lock_file_is_released_although_a_pattern_matches_it() {
    let repo = repository(&[("Cargo.lock", LOCK)]);
    let path = repo.path();
    std::fs::write(path.join(".gitignore"), "Cargo.lock\n").unwrap();
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", "chore: ignore"]);

    bump(path, &[]);

    let released = git(path, &["show", "HEAD:Cargo.lock"]);
    assert!(released.contains("version = \"1.1.0\""), "{released}");
}

#[test]
fn a_failed_sync_is_reported_once_with_custom_version_files() {
    let broken = format!("{MANIFEST}\n[dependencies]\nx = {{ path = \"missing\" }}\n");
    let repo = repository(&[
        ("Cargo.toml", &broken),
        ("Cargo.lock", LOCK),
        ("VERSION", "1.0.0\n"),
        (".git-std.toml", CUSTOM_FILE),
    ]);

    let (_, printed) = bump(repo.path(), &[]);

    let failures = printed.matches("Cargo.lock sync failed").count();
    assert_eq!(failures, 1, "{printed}");
}

/// Only the custom version file changes the member `x`, because Cargo does not
/// publish it.
#[test]
fn a_custom_version_file_alone_syncs_the_lock_file() {
    let x = MANIFEST.replace("one", "x") + "publish = false\n";
    let lock = LOCK.replace("one", "x");
    let repo = repository(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"x\"]\nresolver = \"2\"\n",
        ),
        ("Cargo.lock", &lock),
        ("x/Cargo.toml", &x),
        ("x/src/lib.rs", ""),
        (
            ".git-std.toml",
            "[[version_files]]\npath = \"x/Cargo.toml\"\nregex = '(?m)^version = \"([^\"]+)\"'\n",
        ),
    ]);
    let path = repo.path();

    bump(path, &[]);

    for file in ["x/Cargo.toml", "Cargo.lock"] {
        let released = git(path, &["show", &format!("HEAD:{file}")]);
        assert!(
            released.contains("version = \"1.1.0\""),
            "{file}: {released}"
        );
    }
}

/// The result of `uv` does not matter, because it is not always installed.
#[test]
fn a_custom_version_file_syncs_the_lock_files_of_all_ecosystems() {
    let repo = repository(&[
        ("Cargo.lock", LOCK),
        ("pyproject.toml", "[tool.uv.workspace]\nmembers = [\"p\"]\n"),
        ("uv.lock", "# placeholder\n"),
        ("VERSION", "1.0.0\n"),
        (".git-std.toml", CUSTOM_FILE),
    ]);

    let (_, printed) = bump(repo.path(), &[]);

    assert_eq!(printed.matches("uv.lock ").count(), 1, "{printed}");
}

#[test]
fn the_post_version_hook_sees_the_synced_lock_file() {
    let repo = repository(&[
        ("Cargo.lock", LOCK),
        (
            ".githooks/post-version.hooks",
            "! cp Cargo.lock .git/seen.lock\n",
        ),
    ]);

    bump(repo.path(), &[]);

    let seen = std::fs::read_to_string(repo.path().join(".git/seen.lock")).unwrap();
    assert!(seen.contains("version = \"1.1.0\""), "{seen}");
}
