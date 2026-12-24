//! A file that exists but cannot be read must not be replaced.

use std::path::Path;
use std::process::{Command, Output};

use serde_json::Value;

/// `é` in Latin-1, which is not valid UTF-8.
const OLD: &[u8] = b"# Changelog\n\n## 1.0.0 (2026-01-01)\n\n- caf\xe9\n";
const MONOREPO: &str = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"a\"\n";
const PACKAGE_B: &str = "[[packages]]\nname = \"b\"\npath = \"b\"\n";

fn run(program: impl AsRef<std::ffi::OsStr>, repo: &Path, args: &[&str]) -> Output {
    Command::new(program)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env_remove("GIT_STD_SKIP_HOOKS")
        .current_dir(repo)
        .output()
        .unwrap()
}

fn git(repo: &Path, args: &[&str]) -> String {
    let output = run("git", repo, args);
    assert!(output.status.success(), "git {args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap()
}

fn git_std(repo: &Path, args: &[&str]) -> Output {
    run(assert_cmd::cargo::cargo_bin("git-std"), repo, args)
}

/// A repository at 1.0.0 with the bytes `OLD` in `file` and a `feat` commit in
/// the package `a`. A `pre-bump` hook leaves a file.
fn repository(config: &[u8], file: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path();
    git(repo, &["init", "--quiet", "--initial-branch=main"]);
    git(repo, &["config", "user.name", "Test"]);
    git(repo, &["config", "user.email", "test@test.com"]);
    git(repo, &["config", "core.excludesFile", "/dev/null"]);
    std::fs::create_dir_all(repo.join("a")).unwrap();
    std::fs::create_dir_all(repo.join(".githooks")).unwrap();
    std::fs::write(repo.join(".githooks/pre-bump.hooks"), "touch .git/ran\n").unwrap();
    std::fs::write(repo.join("VERSION"), "1.0.0\n").unwrap();
    std::fs::create_dir_all(repo.join(file).parent().unwrap()).unwrap();
    std::fs::write(repo.join(file), OLD).unwrap();
    std::fs::write(repo.join(".git-std.toml"), config).unwrap();
    git(repo, &["add", "."]);
    git(repo, &["commit", "--quiet", "-m", "chore: initialize"]);
    git(repo, &["tag", "v1.0.0"]);
    git(repo, &["tag", "a@1.0.0"]);
    git(repo, &["tag", "b@1.0.0"]);
    std::fs::write(repo.join("a/file"), "new\n").unwrap();
    git(repo, &["add", "."]);
    git(repo, &["commit", "--quiet", "-m", "feat: add"]);
    dir
}

/// The command must name `file` and the cause, and change nothing.
fn assert_refused(repo: &Path, args: &[&str], code: i32, file: &str) {
    let head = git(repo, &["rev-parse", "HEAD"]);

    let output = git_std(repo, args);

    assert_eq!(output.status.code(), Some(code), "{args:?}: {output:?}");
    let text = String::from_utf8_lossy(&output.stderr);
    let cause = text.split_once(&format!("cannot read {file}: "));
    assert!(
        cause.is_some_and(|(_, cause)| !cause.trim().is_empty()),
        "{text}"
    );
    assert_eq!(git(repo, &["status", "--porcelain"]), "", "{args:?}");
    assert_eq!(git(repo, &["rev-parse", "HEAD"]), head);
    assert_eq!(git(repo, &["tag", "--points-at", "HEAD"]), "");
    assert_eq!(
        git(repo, &["branch", "--format", "%(refname)"]),
        "refs/heads/main\n"
    );
    assert!(!repo.join(".git/ran").exists(), "{args:?}");
}

#[test]
fn a_bump_stops_before_it_changes_anything() {
    for (config, file) in [
        ("", "CHANGELOG.md"),
        (MONOREPO, "CHANGELOG.md"),
        (MONOREPO, "a/CHANGELOG.md"),
    ] {
        let repo = repository(config.as_bytes(), file);
        assert_refused(repo.path(), &["bump"], 2, file);
        assert_refused(repo.path(), &["bump", "--dry-run"], 2, file);

        let output = git_std(repo.path(), &["bump", "--format", "json"]);
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        let error: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert!(error.to_string().contains("GITSTD-IO-READ"), "{error}");

        let output = git_std(repo.path(), &["bump", "--skip-changelog"]);
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        assert_eq!(std::fs::read(repo.path().join(file)).unwrap(), OLD);
    }
}

/// A hook can make the file unreadable after the first check.
#[test]
fn a_bump_checks_again_before_it_writes() {
    for (config, file) in [
        ("", "CHANGELOG.md"),
        (MONOREPO, "CHANGELOG.md"),
        (MONOREPO, "a/CHANGELOG.md"),
    ] {
        let repo = repository(config.as_bytes(), "other");
        let hook = format!("cp other {file}\n");
        std::fs::write(repo.path().join(".githooks/post-version.hooks"), hook).unwrap();
        git(repo.path(), &["add", "."]);
        git(repo.path(), &["commit", "--quiet", "-m", "chore: hook"]);

        let output = git_std(repo.path(), &["bump"]);

        assert_eq!(output.status.code(), Some(2), "{config}{file}: {output:?}");
        assert_eq!(std::fs::read(repo.path().join(file)).unwrap(), OLD);
        assert_eq!(git(repo.path(), &["tag", "--points-at", "HEAD"]), "");
    }
}

/// Only a missing file counts as empty.
#[test]
fn a_directory_stops_the_bump() {
    for config in ["", MONOREPO] {
        let repo = repository(config.as_bytes(), "CHANGELOG.md/file");
        assert_refused(repo.path(), &["bump"], 2, "CHANGELOG.md");
    }
}

#[cfg(unix)]
#[test]
fn a_file_without_read_permission_is_not_replaced() {
    use std::os::unix::fs::PermissionsExt;
    let set_mode = |path: &Path, mode| {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    let repo = repository(b"", "CHANGELOG.md");
    let path = repo.path().join("CHANGELOG.md");
    set_mode(&path, 0o200);
    if std::fs::read(&path).is_ok() {
        return; // The user root can read each file.
    }

    let output = git_std(repo.path(), &["changelog", "-w"]);

    set_mode(&path, 0o600);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert_eq!(std::fs::read(&path).unwrap(), OLD);
}

#[test]
fn a_changelog_that_the_bump_does_not_update_is_not_checked() {
    let config = format!("{MONOREPO}{PACKAGE_B}");
    let repo = repository(config.as_bytes(), "b/CHANGELOG.md");
    let output = git_std(repo.path(), &["bump"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
}

#[test]
fn the_changelog_command_does_not_replace_the_file() {
    for (config, args, file) in [
        ("", &["-w"][..], "CHANGELOG.md"),
        ("", &["-w", "NEWS.md"], "NEWS.md"),
        ("", &["--range", "v1.0.0..HEAD", "-w"], "CHANGELOG.md"),
        (MONOREPO, &["--package", "a", "-w"], "a/CHANGELOG.md"),
        // This adds only a section to the changelog of a package.
        (MONOREPO, &["--full", "-w"], "a/CHANGELOG.md"),
        (
            MONOREPO,
            &["--full", "--package", "a", "-w"],
            "a/CHANGELOG.md",
        ),
    ] {
        let repo = repository(config.as_bytes(), file);
        let args = [&["changelog"], args].concat();
        assert_refused(repo.path(), &args, 1, file);
    }
}

/// The package `b` has no new commit. All changelogs are checked before the
/// first one is written.
#[test]
fn a_full_changelog_needs_the_changelog_of_each_package() {
    let config = format!("{MONOREPO}{PACKAGE_B}");
    let repo = repository(config.as_bytes(), "b/CHANGELOG.md");
    let args = ["changelog", "--full", "-w"];
    assert_refused(repo.path(), &args, 1, "b/CHANGELOG.md");

    // Without `--write`, the files are not used.
    let output = git_std(repo.path(), &["changelog", "--full"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
}

/// `--full` does not use the old content of the root changelog.
#[test]
fn a_full_changelog_replaces_the_file() {
    for config in ["", MONOREPO] {
        let repo = repository(config.as_bytes(), "CHANGELOG.md");
        let output = git_std(repo.path(), &["changelog", "--full", "-w"]);
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        let changelog = std::fs::read_to_string(repo.path().join("CHANGELOG.md")).unwrap();
        assert!(changelog.contains("- add"), "{changelog}");
    }
}

#[test]
fn a_missing_changelog_is_created() {
    for args in [&["bump"][..], &["changelog", "-w"]] {
        let repo = repository(MONOREPO.as_bytes(), "other");
        let output = git_std(repo.path(), args);
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        assert!(repo.path().join("CHANGELOG.md").exists(), "{args:?}");
    }
}

#[test]
fn a_bump_with_a_stable_branch_stops_before_it_creates_the_branch() {
    for args in [
        &["bump", "--stable"][..],
        &["bump", "--stable", "--dry-run"],
    ] {
        let repo = repository(b"# caf\xe9\ntypes = [\"feat\"]\n", "other");
        assert_refused(repo.path(), args, 1, ".git-std.toml");

        for config in ["", MONOREPO] {
            let repo = repository(config.as_bytes(), "CHANGELOG.md");
            assert_refused(repo.path(), args, 2, "CHANGELOG.md");
        }
    }
}

#[test]
fn a_stable_branch_without_a_changelog_does_not_need_the_file() {
    let repo = repository(b"", "CHANGELOG.md");
    let output = git_std(repo.path(), &["bump", "--stable", "--skip-changelog"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let changelog = std::fs::read(repo.path().join("CHANGELOG.md")).unwrap();
    assert_eq!(changelog, OLD);
}
