#[path = "../support/mod.rs"]
mod support;

use std::process::{Command, Output};
use support::TestRepo;

const RELEASE: &str = "--release-as cannot be used with --stable";
const PRE: &str = "--prerelease cannot be used with --stable";
const FIRST: &str = "--first-release cannot be used with --stable";
const MINOR: &str = "--minor needs --stable";
const JSON: &str = "--stable does not expose the versioned JSON bump contract";

fn project(scheme: &str, monorepo: bool, version: &str) -> TestRepo {
    let mut repo =
        TestRepo::new().with_config(&format!("scheme = \"{scheme}\"\nmonorepo = {monorepo}\n"));
    repo.git(&["symbolic-ref", "HEAD", "refs/heads/main"]);
    if monorepo {
        repo.write("a/VERSION", version);
        repo.write(
            ".git-std.toml",
            &format!(
                "scheme = \"{scheme}\"\nmonorepo = true\n[[packages]]\nname = 'a'\npath = 'a'\n"
            ),
        );
    }
    repo.write("VERSION", &format!("{version}\n"));
    repo.git(&["add", "."]);
    repo.add_commit("chore: init");
    repo.create_tag(&format!("v{version}"));
    repo.add_commit("feat: one");
    repo
}

#[track_caller]
fn bump(repo: &TestRepo, args: &[&str], code: i32) -> Output {
    let output = Command::new(TestRepo::bin_path())
        .current_dir(repo.path())
        .env("LC_ALL", "C")
        .arg("bump")
        .args(args)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(code), "{args:?}: {output:?}");
    output
}

#[track_caller]
fn text(repo: &TestRepo, args: &[&str], code: i32) -> String {
    let output = bump(repo, args, code);
    assert!(output.stdout.is_empty());
    String::from_utf8(output.stderr).unwrap()
}

#[track_caller]
fn refused(repo: &TestRepo, args: &[&str], message: &str) {
    assert_eq!(text(repo, args, 2), format!("error: {message}\n"));
}

#[track_caller]
fn json_error(repo: &TestRepo, args: &[&str], message: &str) {
    let output = bump(repo, args, 2);
    assert!(output.stderr.is_empty());
    let error: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(error["status"], "error");
    assert_eq!(error["exit_code"], 2);
    assert_eq!(
        error["diagnostics"],
        serde_json::json!([{
            "code": "GITSTD-INVALID-ARGUMENT", "severity": "error", "message": message,
        }])
    );
}

#[test]
fn rejects_stable_options() {
    for scheme in ["semver", "patch", "calver"] {
        for monorepo in [false, true] {
            let repo = project(scheme, monorepo, "1.0.0");
            for (args, message) in [
                (&["--release-as", "2.0.0"][..], RELEASE),
                (&["--release-as", "minor"][..], RELEASE),
                (&["--prerelease"][..], PRE),
                (&["--prerelease=beta"][..], PRE),
                (&["--first-release"][..], FIRST),
            ] {
                let mut options = vec!["--dry-run", "--stable"];
                options.extend_from_slice(args);
                refused(&repo, &options, message);
            }
        }
    }
}

#[test]
fn stable_conflict_order() {
    let repo = project("semver", false, "1.0.0");
    refused(
        &repo,
        &[
            "--dry-run",
            "--stable",
            "--first-release",
            "--prerelease",
            "--release-as",
            "2.0.0",
        ],
        RELEASE,
    );
    refused(
        &repo,
        &["--dry-run", "--stable", "--first-release", "--prerelease"],
        PRE,
    );
}

#[test]
fn refused_stable_changes_nothing() {
    let repo = project("semver", false, "1.0.0");
    for dirty in [false, true] {
        if dirty {
            repo.write("VERSION", "1.0.1\n");
        }
        let before = repo.snapshot_state();
        let branches = repo.git(&["branch", "--list"]);
        for (args, message) in [
            (&["--prerelease"][..], PRE),
            (&["--release-as", "2.0.0"], RELEASE),
            (&["--first-release"], FIRST),
        ] {
            refused(&repo, &[&["--stable", "--yes"], args].concat(), message);
            assert_eq!(repo.snapshot_state(), before);
            assert_eq!(repo.git(&["branch", "--list"]), branches);
        }
        assert!(repo.git(&["branch", "--list", "stable-v1.0"]).is_empty());
    }
}

#[test]
fn stable_conflict_precedes_calver() {
    let repo = project("calver", false, "1.0.0");
    refused(&repo, &["--dry-run", "--stable", "--prerelease"], PRE);
}

#[test]
fn stable_alone_refused_in_calver() {
    let repo = project("calver", false, "1.0.0");
    assert_eq!(
        text(&repo, &["--dry-run", "--stable"], 1),
        "error: --stable is not supported with scheme = \"calver\"\n"
    );
}

#[test]
fn stable_json_contract_comes_first() {
    let repo = project("semver", false, "1.0.0");
    json_error(
        &repo,
        &["--dry-run", "--stable", "--prerelease", "--format", "json"],
        JSON,
    );
}

#[test]
fn valid_stable_options() {
    let repo = project("semver", false, "1.0.0");
    for (args, version, branch) in [
        (&["--stable"][..], "2.0.0", "stable-v1.0"),
        (&["--stable", "--minor"][..], "1.1.0", "stable-v1.0"),
        (&["--stable=name"][..], "2.0.0", "name"),
        (&["--stable", "--force"][..], "2.0.0", "stable-v1.0"),
    ] {
        let mut options = vec!["--dry-run"];
        options.extend_from_slice(args);
        let report = text(&repo, &options, 0);
        assert!(report.contains(&format!("1.0.0 → {version}")), "{report}");
        assert!(report.contains(branch), "{report}");
    }
    let repo = project("semver", false, "0.9.0");
    let report = text(
        &repo,
        &["--dry-run", "--stable", "--first-major-release"],
        0,
    );
    assert!(report.contains("0.9.0 → 1.0.0"), "{report}");
}

#[test]
fn minor_requires_stable() {
    for scheme in ["semver", "patch", "calver"] {
        for monorepo in [false, true] {
            let repo = project(scheme, monorepo, "1.0.0");
            refused(&repo, &["--dry-run", "--minor"], MINOR);
            json_error(&repo, &["--dry-run", "--minor", "--format", "json"], MINOR);
            let before = repo.snapshot_state();
            let branches = repo.git(&["branch", "--list"]);
            refused(&repo, &["--minor", "--yes"], MINOR);
            assert_eq!(repo.snapshot_state(), before);
            assert_eq!(repo.git(&["branch", "--list"]), branches);
        }
    }
}
