//! `git std version --next` and `--label` with `scheme = "patch"`: the version
//! is the one that `git std bump` plans.

use std::path::Path;

use assert_cmd::Command;

/// Make Git ignore the configuration of the user and of the system.
const NO_USER_CONFIG: [(&str, &str); 2] = [
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
];

fn git(dir: &Path, args: &[&str]) {
    let output = std::process::Command::new("git")
        .current_dir(dir)
        .args(args)
        .envs(NO_USER_CONFIG)
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?} failed");
}

/// A repository at the tag `v1.0.0` with this scheme, then one commit for each
/// message.
fn repository(scheme: &str, messages: &[&str]) -> tempfile::TempDir {
    let config = format!("scheme = \"{scheme}\"\n");
    tagged_repository(&config, &["v1.0.0"], messages)
}

/// A repository with this `.git-std.toml` and these tags on the first commit,
/// then one commit for each message.
fn tagged_repository(config: &str, tags: &[&str], messages: &[&str]) -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    let dir = repo.path();
    git(dir, &["init", "--quiet", "--initial-branch=main"]);
    git(dir, &["config", "user.name", "Test"]);
    git(dir, &["config", "user.email", "test@test.com"]);
    std::fs::write(dir.join(".git-std.toml"), config).unwrap();
    git(dir, &["add", "."]);
    git(dir, &["commit", "--quiet", "-m", "chore: init"]);
    for tag in tags {
        git(dir, &["tag", tag]);
    }
    for message in messages {
        git(dir, &["commit", "--quiet", "--allow-empty", "-m", message]);
    }
    repo
}

/// The standard output of a `git std` command that must exit with the code 0.
fn stdout(dir: &Path, args: &[&str]) -> String {
    let mut command = Command::cargo_bin("git-std").unwrap();
    command.envs(NO_USER_CONFIG).current_dir(dir).args(args);
    let output = command.assert().success().get_output().stdout.clone();
    String::from_utf8(output).unwrap()
}

fn json(dir: &Path, args: &[&str]) -> serde_json::Value {
    serde_json::from_str(&stdout(dir, args)).unwrap()
}

/// The commits after the tag: a feature, a breaking change, a message that is
/// not conventional, and no commit.
const HISTORIES: [&[&str]; 4] = [
    &["feat: add"],
    &["feat!: break"],
    &["not conventional"],
    &[],
];

#[test]
fn next_is_the_next_patch_version() {
    for messages in HISTORIES {
        let repo = repository("patch", messages);
        let next = stdout(repo.path(), &["version", "--next"]);
        assert_eq!(next, "1.0.1\n", "{messages:?}");
    }
}

#[test]
fn the_label_is_patch() {
    for messages in HISTORIES {
        let repo = repository("patch", messages);
        let label = stdout(repo.path(), &["version", "--label"]);
        assert_eq!(label, "patch\n", "{messages:?}");
    }
}

#[test]
fn the_json_output_has_the_same_values() {
    for messages in HISTORIES {
        let repo = repository("patch", messages);
        let fields = json(repo.path(), &["version", "--format", "json"]);
        assert_eq!(fields["version"], "1.0.0", "{messages:?}");
        assert_eq!(fields["next"], "1.0.1", "{messages:?}");
        assert_eq!(fields["label"], "patch", "{messages:?}");
    }
}

#[test]
fn next_is_the_version_that_the_bump_plans() {
    for messages in HISTORIES {
        let repo = repository("patch", messages);
        let next = stdout(repo.path(), &["version", "--next"]);
        let plan = json(
            repo.path(),
            &["bump", "--dry-run", "--force", "--format", "json"],
        );
        assert_eq!(plan["version"], next.trim_end(), "{messages:?}");
    }
}

#[test]
fn the_semver_scheme_still_reads_the_commits() {
    let repo = repository("semver", &["feat: add"]);
    assert_eq!(stdout(repo.path(), &["version", "--next"]), "1.1.0\n");
    assert_eq!(stdout(repo.path(), &["version", "--label"]), "minor\n");

    let repo = repository("semver", &[]);
    assert_eq!(stdout(repo.path(), &["version", "--next"]), "1.0.0\n");
    assert_eq!(stdout(repo.path(), &["version", "--label"]), "none\n");
}

#[test]
fn a_prerelease_gives_the_version_that_the_bump_plans() {
    let repo = tagged_repository("scheme = \"patch\"\n", &["v1.0.1-rc.0"], &["fix: repair"]);
    let dir = repo.path();
    let plan = json(dir, &["bump", "--dry-run", "--format", "json"]);
    assert_eq!(plan["version"], "1.0.2");
    assert_eq!(stdout(dir, &["version", "--next"]), "1.0.2\n");
}

/// Monorepo mode with the patch scheme: the root at 1.0.0 and the package `a`.
fn monorepo(messages: &[&str]) -> tempfile::TempDir {
    let config = "monorepo = true\nscheme = \"patch\"\n\
        [[packages]]\nname = \"a\"\npath = \"a\"\n";
    tagged_repository(config, &["v1.0.0", "a@1.0.0"], messages)
}

/// The bump plans no root version there, so the version does not change.
#[test]
fn a_monorepo_without_a_commit_keeps_its_version() {
    let repo = monorepo(&[]);
    let dir = repo.path();
    assert_eq!(stdout(dir, &["version", "--next"]), "1.0.0\n");
    assert_eq!(stdout(dir, &["version", "--label"]), "none\n");
    let fields = json(dir, &["version", "--format", "json"]);
    assert_eq!(fields["next"], "1.0.0");
    assert_eq!(fields["label"], "none");

    let plan = json(dir, &["bump", "--dry-run", "--format", "json"]);
    assert_eq!(plan["status"], "skipped", "{plan}");
    assert!(plan["root_version"].is_null(), "{plan}");
}

/// The commits change no file of a package: the root has its own plan.
#[test]
fn a_monorepo_with_a_commit_gives_the_root_version_of_the_plan() {
    for messages in &HISTORIES[..3] {
        let repo = monorepo(messages);
        let dir = repo.path();
        let plan = json(dir, &["bump", "--dry-run", "--force", "--format", "json"]);
        assert_eq!(plan["root_version"], "1.0.1", "{messages:?}");
        assert_eq!(stdout(dir, &["version", "--next"]), "1.0.1\n");
        assert_eq!(stdout(dir, &["version", "--label"]), "patch\n");
    }
}

/// The bump plans nothing on a branch without a commit, so there is no next version.
#[test]
fn next_and_label_fail_on_a_branch_without_a_commit() {
    let repo = repository("patch", &[]);
    git(repo.path(), &["checkout", "--quiet", "--orphan", "new"]);
    let run = |args: &[&str]| {
        let mut command = Command::cargo_bin("git-std").unwrap();
        command.envs(NO_USER_CONFIG).current_dir(repo.path());
        command.arg("version").args(args).output().unwrap()
    };

    for flag in ["--next", "--label"] {
        let output = run(&[flag]);
        assert_eq!(output.status.code(), Some(1), "{flag}: {output:?}");
        assert_eq!(output.stdout, b"", "{flag}");
        let error = String::from_utf8(output.stderr).unwrap();
        assert!(error.starts_with("error: fatal:"), "{flag}: {error}");
        assert!(error.contains("HEAD"), "{flag}: {error}");

        let output = run(&[flag, "--format", "json"]);
        assert_eq!(output.status.code(), Some(2), "{flag}: {output:?}");
        let document: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(document["exit_code"], 2, "{flag}: {document}");
        let code = &document["diagnostics"][0]["code"];
        assert_eq!(code, "GITSTD-GIT-OPERATION", "{flag}: {document}");
    }
    let output = run(&[]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(output.stdout, b"1.0.0\n");
}

fn patch_overflow_output(args: &[&str]) -> std::process::Output {
    let repo = tagged_repository(
        "scheme = \"patch\"\n",
        &["v1.0.18446744073709551615"],
        &["fix: repair"],
    );
    Command::cargo_bin("git-std")
        .unwrap()
        .envs(NO_USER_CONFIG)
        .current_dir(repo.path())
        .args(args)
        .output()
        .unwrap()
}

fn assert_patch_overflow(args: &[&str]) {
    let output = patch_overflow_output(args);
    let error = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(1), "{args:?}: {error}");
    assert!(
        error.contains("cannot increase the patch number of 1.0.18446744073709551615"),
        "{error}"
    );
    assert!(!error.contains("panicked"), "{error}");
}

#[test]
fn next_reports_patch_overflow() {
    assert_patch_overflow(&["version", "--next"]);
}

#[test]
fn label_reports_patch_overflow() {
    assert_patch_overflow(&["version", "--label"]);
}

#[test]
fn bump_plan_reports_patch_overflow() {
    assert_patch_overflow(&["bump", "--dry-run"]);
}

#[test]
fn next_and_bump_keep_the_minor_number() {
    let repo = tagged_repository("scheme = \"patch\"\n", &["v1.4.2"], &["fix: repair"]);
    let dir = repo.path();
    assert_eq!(stdout(dir, &["version", "--next"]), "1.4.3\n");
    let plan = json(dir, &["bump", "--dry-run", "--format", "json"]);
    assert_eq!(plan["version"], "1.4.3");
}

#[test]
fn next_accepts_the_largest_patch_as_the_result() {
    let repo = tagged_repository(
        "scheme = \"patch\"\n",
        &["v1.0.18446744073709551614"],
        &["fix: repair"],
    );
    let next = stdout(repo.path(), &["version", "--next"]);
    assert_eq!(next, "1.0.18446744073709551615\n");
}

#[test]
fn bump_reports_patch_overflow_as_a_policy_error_in_json() {
    let output = patch_overflow_output(&["bump", "--dry-run", "--format", "json"]);
    assert_eq!(output.status.code(), Some(1));
    let document: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(document["diagnostics"][0]["code"], "GITSTD-BUMP-POLICY");
}
