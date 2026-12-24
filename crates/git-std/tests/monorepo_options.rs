//! Options and the scheme of `git std bump` in monorepo mode.

use std::path::Path;

use serde_json::Value;

/// Make Git ignore the configuration of the user and of the system.
const NO_USER_CONFIG: [(&str, &str); 2] = [
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
];

const PACKAGES: &str = "[[packages]]\nname = \"a\"\npath = \"a\"\n\
    [[packages]]\nname = \"b\"\npath = \"b\"\n";

fn git(path: &Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .args(args)
        .envs(NO_USER_CONFIG)
        .current_dir(path)
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap()
}

/// A monorepo with the given scheme and root tag, the packages `a` and `b` at
/// 1.0.0, and one new commit that changes `a`.
fn monorepo(scheme: &str, root_tag: &str, packages: &str, commit: &str) -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    let path = repo.path();
    git(path, &["init", "--quiet", "--initial-branch=main"]);
    git(path, &["config", "user.name", "Test"]);
    git(path, &["config", "user.email", "test@test.com"]);
    let config = format!("scheme = \"{scheme}\"\nmonorepo = true\n{packages}");
    std::fs::write(path.join(".git-std.toml"), config).unwrap();
    for name in ["a", "b"] {
        std::fs::create_dir(path.join(name)).unwrap();
        std::fs::write(path.join(name).join("file"), "old\n").unwrap();
    }
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", "chore: initialize"]);
    for tag in [root_tag, "a@1.0.0", "b@1.0.0"] {
        git(path, &["tag", tag]);
    }
    std::fs::write(path.join("a/file"), "new\n").unwrap();
    git(path, &["commit", "--quiet", "--all", "-m", commit]);
    repo
}

fn bump(path: &Path, args: &[&str]) -> std::process::Output {
    assert_cmd::Command::cargo_bin("git-std")
        .unwrap()
        .arg("bump")
        .args(args)
        .envs(NO_USER_CONFIG)
        .current_dir(path)
        .output()
        .unwrap()
}

/// Bump, check that it fails with `code` and `message` as text and as JSON, and
/// that it changes nothing.
fn assert_refused(path: &Path, args: &[&str], code: i32, message: &str) {
    let before = (git(path, &["tag"]), git(path, &["rev-parse", "HEAD"]));
    for format in ["text", "json"] {
        for dry_run in [&[][..], &["--dry-run"]] {
            let output = bump(path, &[args, dry_run, &["--format", format]].concat());

            assert_eq!(output.status.code(), Some(code), "{args:?}: {output:?}");
            let printed = if format == "json" {
                let error: Value = serde_json::from_slice(&output.stdout).unwrap();
                error.to_string()
            } else {
                String::from_utf8(output.stderr).unwrap()
            };
            assert!(printed.contains(message), "{args:?}: {printed}");
        }
    }
    let after = (git(path, &["tag"]), git(path, &["rev-parse", "HEAD"]));
    assert_eq!(after, before);
    assert_eq!(git(path, &["status", "--porcelain"]), "");
}

/// The new versions of the root and of the packages, without applying them.
fn planned(path: &Path, args: &[&str]) -> (Option<String>, Vec<String>) {
    let output = bump(path, &[args, &["--dry-run", "--format", "json"]].concat());
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let plan: Value = serde_json::from_slice(&output.stdout).unwrap();
    let packages = plan["packages"].as_array().unwrap().iter().map(|package| {
        let text = |key: &str| package[key].as_str().unwrap();
        format!("{} {}", text("name"), text("new_version"))
    });
    let root = plan["root_version"].as_str().map(str::to_string);
    (root, packages.collect())
}

#[test]
fn unsupported_options_stop_the_bump() {
    let repo = monorepo("semver", "v3.0.0", PACKAGES, "feat: add");
    for (args, option) in [
        (&["--prerelease"][..], "--prerelease"),
        (&["--prerelease=beta"], "--prerelease"),
        (&["--first-release"], "--first-release"),
        (&["--first-major-release"], "--first-major-release"),
        (&["--release-as", "4.0.0"], "--release-as"),
        (&["--release-as", "4.0.0", "-p", "a"], "--release-as"),
        (&["--release-as", "major"], "--package"),
    ] {
        assert_refused(repo.path(), args, 2, option);
    }
}

#[test]
fn release_as_a_level_applies_to_the_named_packages() {
    let repo = monorepo("semver", "v3.0.0", PACKAGES, "feat: add");

    let plan = planned(
        repo.path(),
        &["--release-as", "major", "-p", "a", "-p", "b"],
    );

    let packages = ["a 2.0.0", "b 2.0.0"].map(str::to_string).to_vec();
    assert_eq!(plan, (Some("3.1.0".to_string()), packages));
}

#[test]
fn release_as_a_level_does_not_need_a_commit_with_a_version_bump() {
    let repo = monorepo("semver", "v3.0.0", PACKAGES, "docs: explain");

    let plan = planned(repo.path(), &["--release-as", "patch", "-p", "a"]);

    assert_eq!(plan, (None, vec!["a 1.0.1".to_string()]));
}

#[test]
fn release_as_a_level_is_refused_for_a_calver_package() {
    let packages = format!("{PACKAGES}scheme = \"calver\"\n");
    let repo = monorepo("semver", "v3.0.0", &packages, "feat: add");

    let args = ["--release-as", "major", "-p", "a", "-p", "b"];

    assert_refused(repo.path(), &args, 2, "calver");
}

#[test]
fn release_as_a_level_is_refused_when_the_global_scheme_is_calver() {
    let repo = monorepo("calver", "v2020.1.7", PACKAGES, "feat: add");

    let args = ["--release-as", "major", "-p", "a"];

    assert_refused(repo.path(), &args, 2, "calver");
}

/// `--stable` creates a branch and has its own rules.
#[test]
fn stable_accepts_the_confirmation_of_a_first_major_release() {
    let repo = monorepo("semver", "v0.9.0", PACKAGES, "feat: add");

    let output = bump(
        repo.path(),
        &["--stable", "--first-major-release", "--dry-run"],
    );

    assert_eq!(output.status.code(), Some(0), "{output:?}");
}

#[test]
fn the_root_version_follows_the_calver_scheme() {
    // Any commit gives a new version, as for a package.
    for commit in ["fix: repair", "chore: tidy"] {
        let repo = monorepo("calver", "v2020.1.7", PACKAGES, commit);
        let path = repo.path();

        let output = bump(path, &["--format", "json"]);

        assert_eq!(output.status.code(), Some(0), "{output:?}");
        let result: Value = serde_json::from_slice(&output.stdout).unwrap();
        let version = result["root_version"].as_str().unwrap();
        let (year, rest) = version.split_once('.').unwrap();
        assert!(year.parse::<u32>().unwrap() >= 2026, "{version}");
        assert!(rest.ends_with(".0"), "{version}");
        let tag = format!("v{version}");
        assert_eq!(git(path, &["tag", "--points-at", "HEAD", "v*"]).trim(), tag);
    }
}

#[test]
fn the_root_gets_no_calver_version_without_a_new_commit() {
    let repo = monorepo("calver", "v2020.1.7", PACKAGES, "fix: repair");
    let path = repo.path();
    git(path, &["tag", "--force", "v2020.1.7"]);

    let (root, packages) = planned(path, &[]);

    assert_eq!(root, None);
    assert_eq!(packages.len(), 1, "{packages:?}");
}

#[test]
fn a_second_calver_release_in_the_same_period_increments_the_patch() {
    let repo = monorepo("calver", "v2020.1.7", PACKAGES, "fix: repair");
    let path = repo.path();
    let first = planned(path, &[]).0.unwrap();
    git(path, &["tag", &format!("v{first}")]);
    git(
        path,
        &["commit", "--quiet", "--allow-empty", "-m", "fix: more"],
    );

    // The period can change between the two plans.
    let second = planned(path, &[]).0.unwrap();

    let period = |version: &str| version.rsplit_once('.').unwrap().0.to_string();
    if period(&first) == period(&second) {
        assert_eq!(second, format!("{}.1", period(&first)));
    }
}

#[test]
fn the_root_version_follows_the_patch_scheme() {
    let repo = monorepo("patch", "v3.0.0", PACKAGES, "feat: add");

    assert_eq!(planned(repo.path(), &[]).0.unwrap(), "3.0.1");
}

#[test]
fn a_breaking_change_needs_force_with_the_patch_scheme() {
    let repo = monorepo("patch", "v3.0.0", PACKAGES, "feat!: replace");

    assert_refused(repo.path(), &[], 1, "--force");
    assert_eq!(planned(repo.path(), &["--force"]).0.unwrap(), "3.0.1");
}
