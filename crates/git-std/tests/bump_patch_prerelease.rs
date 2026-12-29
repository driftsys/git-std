use std::path::Path;

use assert_cmd::Command;

const MESSAGE: &str = "--prerelease is not supported with scheme = \"patch\"";
const NO_USER_CONFIG: [(&str, &str); 2] = [
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
];

fn git(dir: &Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .current_dir(dir)
        .envs(NO_USER_CONFIG)
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?} failed");
    String::from_utf8(output.stdout).unwrap()
}

fn repository() -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    let dir = repo.path();
    git(dir, &["init", "--quiet", "--initial-branch=main"]);
    git(dir, &["config", "user.name", "Test"]);
    git(dir, &["config", "user.email", "test@example.com"]);
    std::fs::write(dir.join(".git-std.toml"), "scheme = \"patch\"\n").unwrap();
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"p\"\nversion = \"1.0.0\"\n",
    )
    .unwrap();
    git(dir, &["add", "."]);
    git(dir, &["commit", "-m", "chore: init"]);
    git(dir, &["tag", "v1.0.0"]);
    git(dir, &["commit", "--allow-empty", "-m", "fix: one"]);
    repo
}

fn bump(dir: &Path, args: &[&str]) -> assert_cmd::assert::Assert {
    Command::cargo_bin("git-std")
        .unwrap()
        .current_dir(dir)
        .envs(NO_USER_CONFIG)
        .arg("bump")
        .args(args)
        .assert()
}

#[test]
fn the_patch_scheme_refuses_a_prerelease() {
    let repo = repository();
    for args in [
        &["--prerelease", "--dry-run"][..],
        &["--release-as", "minor", "--prerelease", "--dry-run"],
        &["--prerelease=beta", "--dry-run"],
        &["--prerelease", "--first-release", "--dry-run"],
    ] {
        bump(repo.path(), args)
            .code(2)
            .stdout("")
            .stderr(format!("error: {MESSAGE}\n"));
    }
}

#[test]
fn the_refusal_is_a_json_error() {
    let repo = repository();
    let result = bump(
        repo.path(),
        &["--prerelease", "--dry-run", "--format", "json"],
    )
    .code(2)
    .stderr("");
    let error: serde_json::Value = serde_json::from_slice(&result.get_output().stdout).unwrap();
    assert_eq!(error["status"], "error");
    assert_eq!(error["exit_code"], 2);
    assert_eq!(
        error["diagnostics"],
        serde_json::json!([{
            "code": "GITSTD-INVALID-ARGUMENT",
            "severity": "error",
            "message": MESSAGE,
        }])
    );
}

#[test]
fn a_refused_prerelease_changes_nothing() {
    let repo = repository();
    let dir = repo.path();
    let head = git(dir, &["rev-parse", "HEAD"]);
    bump(dir, &["--prerelease", "--yes"])
        .code(2)
        .stderr(format!("error: {MESSAGE}\n"));
    assert_eq!(git(dir, &["status", "--porcelain"]), "");
    assert_eq!(git(dir, &["tag"]), "v1.0.0\n");
    assert_eq!(git(dir, &["rev-parse", "HEAD"]), head);
}

#[test]
fn the_patch_scheme_without_the_flag_is_unchanged() {
    let repo = repository();
    let result = bump(repo.path(), &["--dry-run", "--format", "json"]).success();
    let plan: serde_json::Value = serde_json::from_slice(&result.get_output().stdout).unwrap();
    assert_eq!(plan["version"], "1.0.1");
}

#[test]
fn prerelease_is_refused_before_a_breaking_change() {
    let repo = repository();
    git(
        repo.path(),
        &["commit", "--allow-empty", "-m", "feat!: big"],
    );
    bump(repo.path(), &["--prerelease", "--dry-run"])
        .code(2)
        .stderr(format!("error: {MESSAGE}\n"));
}

#[test]
fn stable_ignores_prerelease_on_a_patch_branch() {
    let repo = repository();
    bump(repo.path(), &["--stable", "--prerelease", "--dry-run"]).success();
}

#[test]
fn first_release_reports_the_existing_patch_tag_as_json() {
    let repo = repository();
    let result = bump(
        repo.path(),
        &["--first-release", "--dry-run", "--format", "json"],
    )
    .code(2)
    .stderr("");
    let error: serde_json::Value = serde_json::from_slice(&result.get_output().stdout).unwrap();
    assert_eq!(error["status"], "error");
    assert_eq!(error["exit_code"], 2);
    assert_eq!(
        error["diagnostics"],
        serde_json::json!([{
            "code": "GITSTD-BUMP-PLAN",
            "severity": "error",
            "message": "tag 'v1.0.0' already exists, so this version is already released (to continue after it, commit this version in the version files first)",
        }])
    );
}
