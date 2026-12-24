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
    git(path, &["config", "core.excludesFile", "/dev/null"]);
    let config = format!("scheme = \"{scheme}\"\nmonorepo = true\n{packages}");
    std::fs::write(path.join(".git-std.toml"), config).unwrap();
    for name in ["a", "b"] {
        std::fs::create_dir(path.join(name)).unwrap();
        std::fs::write(path.join(name).join("file"), "old\n").unwrap();
    }
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", "feat: old"]);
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
/// that it changes nothing. Exit code 1 is for a refused breaking change.
fn assert_refused(path: &Path, args: &[&str], code: i32, message: &str) {
    let before = (git(path, &["tag"]), git(path, &["rev-parse", "HEAD"]));
    for format in ["text", "json"] {
        for dry_run in [&[][..], &["--dry-run"]] {
            let output = bump(path, &[args, dry_run, &["--format", format]].concat());

            assert_eq!(output.status.code(), Some(code), "{args:?}: {output:?}");
            let printed = if format == "json" {
                let error: Value = serde_json::from_slice(&output.stdout).unwrap();
                let error = error.to_string();
                let error_code = match code {
                    1 => "GITSTD-BUMP-POLICY",
                    _ => "GITSTD-INVALID-ARGUMENT",
                };
                assert!(error.contains(error_code), "{args:?}: {error}");
                error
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
    let only_a_level = "--release-as supports only patch, minor or major";
    for (args, message) in [
        (&["--prerelease"][..], "--prerelease is not"),
        (&["--prerelease=beta"], "--prerelease is not"),
        (&["--first-release"], "--first-release is not"),
        (&["--first-major-release"], "--first-major-release is not"),
        (&["--release-as", "4.0.0"], only_a_level),
    ] {
        assert_refused(repo.path(), args, 2, message);
        assert_refused(repo.path(), &[args, &["-p", "a"]].concat(), 2, message);
    }
    let needs_package = "--release-as needs --package";
    assert_refused(repo.path(), &["--release-as", "major"], 2, needs_package);
}

#[test]
fn expect_plan_stops_the_bump() {
    let repo = monorepo("semver", "v3.0.0", PACKAGES, "feat: add");

    let output = bump(repo.path(), &["--expect-plan", "x"]);

    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let text = String::from_utf8(output.stderr).unwrap();
    assert!(text.contains("--expect-plan is supported only"), "{text}");
    assert_eq!(git(repo.path(), &["status", "--porcelain"]), "");
}

#[test]
fn an_unsupported_option_is_reported_before_uncommitted_changes() {
    let repo = monorepo("semver", "v3.0.0", PACKAGES, "feat: add");
    std::fs::write(repo.path().join("b/file"), "uncommitted\n").unwrap();

    let output = bump(repo.path(), &["--prerelease"]);

    let text = String::from_utf8(output.stderr).unwrap();
    assert!(text.contains("--prerelease is not"), "{text}");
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
fn release_as_a_level_is_refused_for_a_package_without_a_tag() {
    let repo = monorepo("semver", "v3.0.0", PACKAGES, "feat: add");
    git(repo.path(), &["tag", "--delete", "b@1.0.0"]);

    let args = ["--release-as", "major", "-p", "a", "-p", "b"];

    assert_refused(repo.path(), &args, 2, "'b' has no release tag");
    // A package that is not named has no effect.
    let plan = planned(repo.path(), &["--release-as", "major", "-p", "a"]);
    assert_eq!(plan.1, ["a 2.0.0"]);
}

#[test]
fn release_as_a_level_finds_the_release_tag_with_the_tag_template() {
    let versioning = "[versioning]\ntag_template = \"{name}-v{version}\"\n";
    let packages = format!("{versioning}{PACKAGES}");
    let repo = monorepo("semver", "v3.0.0", &packages, "feat: add");
    git(repo.path(), &["tag", "a-v1.5.0", "HEAD~1"]);

    let plan = planned(repo.path(), &["--release-as", "minor", "-p", "a"]);

    assert_eq!(plan.1, ["a 1.6.0"]);
    // The tag b@1.0.0 does not follow the template.
    let args = ["--release-as", "minor", "-p", "b"];
    assert_refused(repo.path(), &args, 2, "'b' has no release tag");
}

#[test]
fn a_forced_level_is_applied_and_named_as_the_reason() {
    let repo = monorepo("semver", "v3.0.0", PACKAGES, "docs: explain");
    let path = repo.path();
    let args = ["--release-as", "Major", "-p", "a"];

    let dry_run = |args: &[&str]| {
        let output = bump(path, &[args, &["--dry-run"]].concat());
        String::from_utf8(output.stderr).unwrap()
    };
    let text = dry_run(&args);
    assert!(text.contains("(forced major)"), "{text}");
    let text = dry_run(&["--release-as", "patch", "-p", "a"]);
    assert!(text.contains("(forced patch)"), "{text}");

    let applied = bump(path, &args);

    assert_eq!(applied.status.code(), Some(0), "{applied:?}");
    let tags = git(path, &["tag", "--points-at", "HEAD"]);
    assert_eq!(tags, "a@2.0.0\n");
    let changelog = std::fs::read_to_string(path.join("a/CHANGELOG.md")).unwrap();
    assert!(changelog.contains("2.0.0"), "{changelog}");
}

#[test]
fn release_as_a_level_is_refused_for_a_calver_package() {
    let packages = format!("{PACKAGES}scheme = \"calver\"\n");
    let repo = monorepo("semver", "v3.0.0", &packages, "feat: add");

    let args = ["--release-as", "major", "-p", "a", "-p", "b"];

    assert_refused(repo.path(), &args, 2, "not supported for 'b'");
    // A calver package that is not named has no effect.
    let plan = planned(repo.path(), &["--release-as", "major", "-p", "a"]);
    assert_eq!(plan.1, ["a 2.0.0"]);
}

#[test]
fn release_as_a_level_works_for_a_semver_package_when_the_global_scheme_is_calver() {
    let packages = format!("{PACKAGES}scheme = \"semver\"\n");
    let repo = monorepo("calver", "v2020.1.7", &packages, "feat: add");

    let plan = planned(repo.path(), &["--release-as", "minor", "-p", "b"]);

    assert_eq!(plan.1, ["b 1.1.0"]);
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
    for commit in ["fix: repair", "chore: tidy", "update things"] {
        let repo = monorepo("calver", "v2020.1.7", PACKAGES, commit);
        let path = repo.path();

        let output = bump(path, &["--format", "json"]);

        assert_eq!(output.status.code(), Some(0), "{output:?}");
        let result: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(result["root_previous_version"], "2020.1.7");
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
fn the_root_version_follows_the_calver_format_and_the_tag_prefix() {
    let versioning = "[versioning]\ncalver_format = \"YY.0M.PATCH\"\ntag_prefix = \"rel-\"\n";
    let packages = format!("{versioning}{PACKAGES}");
    let repo = monorepo("calver", "rel-20.01.7", &packages, "fix: repair");
    let path = repo.path();

    let output = bump(path, &["--dry-run", "--format", "json"]);

    let plan: Value = serde_json::from_slice(&output.stdout).unwrap();
    // This version is not valid semver, because of the leading zero.
    assert_eq!(plan["root_previous_version"], "20.01.7");
    let version = plan["root_version"].as_str().unwrap();
    let parts: Vec<&str> = version.split('.').collect();
    assert_eq!((parts[0].len(), parts[1].len(), parts[2]), (2, 2, "0"));
    assert_eq!(plan["root_tag"], format!("rel-{version}"));
}

#[test]
fn the_root_changelog_lists_the_commits_since_the_last_root_tag() {
    for (scheme, tag) in [("semver", "v3.0.0"), ("calver", "v2020.1.7")] {
        let repo = monorepo(scheme, tag, PACKAGES, "feat: add");

        let output = bump(repo.path(), &["--format", "json"]);

        let result: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(result["root_previous_version"], tag[1..], "{scheme}");
        let changelog = std::fs::read_to_string(repo.path().join("CHANGELOG.md")).unwrap();
        assert!(changelog.contains("- add"), "{scheme}: {changelog}");
        assert!(!changelog.contains("- old"), "{scheme}: {changelog}");
    }
}

#[test]
fn a_commit_before_the_last_root_tag_gives_no_new_root_version() {
    let repo = monorepo("semver", "v3.0.0", PACKAGES, "docs: explain");
    git(repo.path(), &["tag", "--delete", "a@1.0.0"]);

    let (root, packages) = planned(repo.path(), &[]);

    assert_eq!(root, None);
    assert_eq!(packages, ["a 0.1.0"]);
}

#[test]
fn a_bump_without_release_as_names_the_kind_of_change() {
    let repo = monorepo("semver", "v3.0.0", PACKAGES, "feat: add");

    let output = bump(repo.path(), &["--dry-run"]);

    let text = String::from_utf8(output.stderr).unwrap();
    assert!(text.contains("(minor \u{2014} new feature)"), "{text}");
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
    // Any commit gives a new version, as in a repository with one package.
    for commit in ["feat: add", "chore: tidy", "update things"] {
        let repo = monorepo("patch", "v3.0.0", PACKAGES, commit);

        assert_eq!(planned(repo.path(), &[]).0.unwrap(), "3.0.1", "{commit}");
    }

    let repo = monorepo("patch", "v3.0.0", PACKAGES, "feat: add");
    git(repo.path(), &["tag", "v3.0.1"]);

    // The package `a` gets a new version, but the root has no new commit.
    assert_eq!(planned(repo.path(), &[]).0, None);
}

#[test]
fn a_breaking_change_needs_force_with_the_patch_scheme() {
    let repo = monorepo("patch", "v3.0.0", PACKAGES, "feat!: replace");

    assert_refused(repo.path(), &[], 1, "--force");
    assert_refused(repo.path(), &["-p", "b"], 1, "--force");
    assert_eq!(planned(repo.path(), &["--force"]).0.unwrap(), "3.0.1");
}
