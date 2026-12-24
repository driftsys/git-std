//! `scheme = "patch"` for the packages in monorepo mode.

use std::path::Path;
use std::process::{Command, Output};

const PACKAGES: &str = "[[packages]]\nname = \"b\"\npath = \"b\"\n\
    [[packages]]\nname = \"a\"\npath = \"a\"\n";
const BOTH: [&str; 2] = ["a", "b"];

fn run(program: impl AsRef<std::ffi::OsStr>, repo: &Path, args: &[&str]) -> Output {
    Command::new(program)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .current_dir(repo)
        .output()
        .unwrap()
}

fn git(repo: &Path, args: &[&str]) -> String {
    let output = run("git", repo, args);
    assert!(output.status.success(), "git {args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap()
}

/// The package `a` is at 1.0.0, `b` at 2.0.0 and the root at 3.0.0. A new commit
/// changes the packages `changed`. `a` comes last in the configuration, so
/// `extra` is a setting of `a`.
fn monorepo(global: &str, extra: &str, commit: &str, changed: &[&str]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path();
    git(repo, &["init", "--quiet", "--initial-branch=main"]);
    git(repo, &["config", "user.name", "Test"]);
    git(repo, &["config", "user.email", "test@test.com"]);
    git(repo, &["config", "core.excludesFile", "/dev/null"]);
    let config = format!("monorepo = true\n{global}{PACKAGES}{extra}");
    std::fs::write(repo.join(".git-std.toml"), config).unwrap();
    git(repo, &["add", "."]);
    git(repo, &["commit", "--quiet", "-m", "chore: initialize"]);
    for tag in ["v3.0.0", "a@1.0.0", "b@2.0.0"] {
        git(repo, &["tag", tag]);
    }
    commit_change(repo, commit, changed);
    dir
}

/// Change a file in each of `packages` and commit.
fn commit_change(repo: &Path, message: &str, packages: &[&str]) {
    for package in packages {
        std::fs::create_dir_all(repo.join(package)).unwrap();
        let file = repo.join(package).join("file");
        let content = std::fs::read_to_string(&file).unwrap_or_default();
        std::fs::write(file, content + "new\n").unwrap();
    }
    git(repo, &["add", "."]);
    git(repo, &["commit", "--quiet", "-m", message]);
}

const PATCH: &str = "scheme = \"patch\"\n";

fn bump(repo: &Path, args: &[&str]) -> Output {
    let program = assert_cmd::cargo::cargo_bin("git-std");
    run(program, repo, &[&["bump"], args].concat())
}

/// Bump and return the tags of the release.
fn released(repo: &Path, args: &[&str]) -> Vec<String> {
    let output = bump(repo, args);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let tags = git(repo, &["tag", "--points-at", "HEAD"]);
    tags.lines().map(str::to_string).collect()
}

fn assert_refused(repo: &Path, args: &[&str], code: i32, message: &str) {
    let refs = git(repo, &["for-each-ref"]);
    let output = bump(repo, args);
    assert_eq!(output.status.code(), Some(code), "{output:?}");
    let text = String::from_utf8(output.stderr).unwrap();
    assert!(text.contains(message), "{text}");
    assert_eq!(git(repo, &["for-each-ref"]), refs);
    assert_eq!(git(repo, &["status", "--porcelain"]), "");
}

#[test]
fn a_package_with_the_patch_scheme_gets_only_patch_versions() {
    let repo = monorepo("", PATCH, "feat: add", &BOTH);
    let tags = released(repo.path(), &[]);
    assert_eq!(tags, ["a@1.0.1", "b@2.1.0", "v3.1.0"]);
}

#[test]
fn a_package_can_override_the_global_patch_scheme() {
    let semver = "scheme = \"semver\"\n";
    let repo = monorepo(PATCH, semver, "feat: add", &BOTH);
    let tags = released(repo.path(), &[]);
    assert_eq!(tags, ["a@1.1.0", "b@2.0.1", "v3.0.1"]);
}

/// As for the root and in a repository with one package.
#[test]
fn any_commit_gives_a_new_patch_version() {
    for commit in ["chore: tidy", "not a conventional commit"] {
        let repo = monorepo("", PATCH, commit, &BOTH);
        assert_eq!(released(repo.path(), &[]), ["a@1.0.1"], "{commit}");
    }
}

#[test]
fn a_package_without_a_new_commit_keeps_its_version() {
    let repo = monorepo("", PATCH, "feat: add", &["b"]);
    assert_eq!(released(repo.path(), &[]), ["b@2.1.0", "v3.1.0"]);
}

#[test]
fn a_breaking_change_needs_force() {
    for (global, extra, forced) in [
        ("", PATCH, ["a@1.0.1", "b@3.0.0", "v4.0.0"]),
        (PATCH, "", ["a@1.0.1", "b@2.0.1", "v3.0.1"]),
    ] {
        let repo = monorepo(global, extra, "feat!: replace", &BOTH);
        let message = "breaking change not allowed for 'a' with scheme = \"patch\"";
        assert_refused(repo.path(), &["-p", "a"], 1, message);
        assert_refused(repo.path(), &["--dry-run", "-p", "a"], 1, message);
        assert_eq!(released(repo.path(), &["--force"]), forced);
    }
}

/// The breaking change must be in the package with the patch scheme.
#[test]
fn a_breaking_change_in_another_package_does_not_stop_the_bump() {
    let repo = monorepo("", PATCH, "fix: correct", &["a"]);
    commit_change(repo.path(), "feat!: replace", &["b"]);
    assert_eq!(released(repo.path(), &[]), ["a@1.0.1", "b@3.0.0", "v4.0.0"]);
}

/// The position of the breaking change has no effect, and several commits give
/// one patch version.
#[test]
fn a_breaking_change_is_found_among_other_commits() {
    let repo = monorepo("", PATCH, "fix: first", &["a"]);
    commit_change(repo.path(), "feat!: replace", &["a"]);
    commit_change(repo.path(), "fix: last", &["a"]);

    assert_refused(repo.path(), &[], 1, "breaking change not allowed for 'a'");
    assert_eq!(released(repo.path(), &["--force"]), ["a@1.0.1", "v4.0.0"]);
}

#[test]
fn release_as_accepts_only_patch() {
    for (global, extra, root) in [("", PATCH, "v3.1.0"), (PATCH, "", "v3.0.1")] {
        let repo = monorepo(global, extra, "feat: add", &BOTH);
        let message = "--release-as minor/major is not supported for 'a' with scheme = \"patch\"";
        for level in ["minor", "major"] {
            let args = ["--release-as", level, "-p", "a"];
            assert_refused(repo.path(), &args, 2, message);
            // --force is only for breaking changes.
            assert_refused(repo.path(), &[&args[..], &["--force"]].concat(), 2, message);
        }
        let args = ["--release-as", "patch", "-p", "a"];
        assert_eq!(released(repo.path(), &args), ["a@1.0.1", root]);
    }
}

#[test]
fn release_as_checks_each_named_package() {
    let repo = monorepo("", PATCH, "feat: add", &BOTH);
    let args = ["--release-as", "minor", "-p", "b", "-p", "a"];
    assert_refused(repo.path(), &args, 2, "not supported for 'a'");
}

#[test]
fn release_as_accepts_minor_for_a_semver_package_in_a_patch_repository() {
    let repo = monorepo(PATCH, "scheme = \"semver\"\n", "fix: correct", &["a"]);
    let args = ["--release-as", "minor", "-p", "a"];
    assert_eq!(released(repo.path(), &args), ["a@1.1.0", "v3.0.1"]);
}

#[test]
fn release_as_patch_does_not_allow_a_breaking_change() {
    let repo = monorepo("", PATCH, "feat!: replace", &["a"]);
    let args = ["--release-as", "patch", "-p", "a"];
    assert_refused(repo.path(), &args, 1, "breaking change not allowed for 'a'");
    let forced = [&args[..], &["--force"]].concat();
    assert_eq!(released(repo.path(), &forced), ["a@1.0.1", "v4.0.0"]);
}

/// `b` depends on `a` and has no new commit.
#[test]
fn a_dependent_package_gets_a_patch_version_too() {
    let repo = monorepo(PATCH, "", "chore: tidy", &BOTH);
    let manifests = [
        (
            "package.json",
            r#"{ "private": true, "workspaces": ["a", "b"] }"#,
        ),
        ("a/package.json", r#"{ "name": "a", "version": "1.0.0" }"#),
        (
            "b/package.json",
            r#"{ "name": "b", "version": "2.0.0", "dependencies": { "a": "*" } }"#,
        ),
    ];
    for (name, content) in manifests {
        std::fs::write(repo.path().join(name), content).unwrap();
    }
    commit_change(repo.path(), "chore: add manifests", &BOTH);
    for tag in ["v3.0.0", "a@1.0.0", "b@2.0.0"] {
        git(repo.path(), &["tag", "--force", tag]);
    }
    commit_change(repo.path(), "chore: tidy", &["a"]);

    assert_eq!(released(repo.path(), &[]), ["a@1.0.1", "b@2.0.1", "v3.0.1"]);
}

/// The package `a` is not released yet, so a commit in its history cannot break
/// anything.
#[test]
fn the_first_release_does_not_need_force() {
    for (global, extra) in [("", PATCH), (PATCH, "")] {
        for commit in ["feat!: replace", "chore: tidy"] {
            let repo = monorepo(global, extra, commit, &["a"]);
            git(repo.path(), &["tag", "--delete", "a@1.0.0"]);
            // The root has its own rule, so it gets no new commit.
            git(repo.path(), &["tag", "--force", "v3.0.0"]);

            let plan = String::from_utf8(bump(repo.path(), &["--dry-run"]).stderr).unwrap();
            let tags = released(repo.path(), &[]);

            assert!(plan.contains("a: none \u{2192} 0.1.0 (patch)"), "{plan}");
            assert_eq!(tags, ["a@0.1.0"], "{commit}");
        }
    }
}

#[test]
fn a_semver_package_gets_no_first_release_from_any_commit() {
    let repo = monorepo("", "", "chore: tidy", &["a"]);
    git(repo.path(), &["tag", "--delete", "a@1.0.0"]);
    assert!(released(repo.path(), &[]).is_empty());
}

/// The first release of the root needs --force, unlike the one of a package.
#[test]
fn the_first_release_of_the_root_needs_force() {
    let repo = monorepo(PATCH, "", "feat!: replace", &["a"]);
    git(repo.path(), &["tag", "--delete", "v3.0.0", "a@1.0.0"]);
    let message = "breaking change not allowed with scheme = \"patch\"";
    assert_refused(repo.path(), &[], 1, message);
    assert_eq!(released(repo.path(), &["--force"]), ["a@0.1.0", "v0.0.1"]);
}

/// The level does not come from the kind of change.
#[test]
fn the_plan_does_not_name_a_kind_of_change() {
    for (commit, args) in [
        ("feat: add", &["--dry-run"][..]),
        ("feat!: replace", &["--dry-run", "--force"]),
    ] {
        let repo = monorepo("", PATCH, commit, &["a"]);
        let output = bump(repo.path(), args);
        let text = String::from_utf8(output.stderr).unwrap();
        assert!(text.contains("a: 1.0.0 \u{2192} 1.0.1 (patch)"), "{text}");
    }
}

#[test]
fn a_refused_breaking_change_is_reported_as_json() {
    let repo = monorepo("", PATCH, "feat!: replace", &BOTH);
    let output = bump(repo.path(), &["--format", "json"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let error: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let error = error.to_string();
    assert!(error.contains("GITSTD-BUMP-POLICY"), "{error}");
    assert!(error.contains("not allowed for 'a'"), "{error}");
}
