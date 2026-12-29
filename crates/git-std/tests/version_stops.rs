//! Release checks for version queries.
mod version_plan;

use std::{fs, path::Path};
use version_plan::{PLAN, command, git, json, repository, stdout};

const TAG: &str = "tag 'v1.4.1' already exists, so this version is already released (to continue after it, commit this version in the version files first)";
const FILE: &str = "cannot write Cargo.toml: it is not a valid TOML file";
const BROKEN: &str = "[package]\nname = 'demo'\nversion = '1.4.0'\n[broken";

fn tagged(scheme: &str, monorepo: bool, message: &str, collision: bool) -> tempfile::TempDir {
    let repo = repository(scheme, monorepo, None, "chore: init");
    let dir = repo.path();
    git(dir, &["tag", "v1.4.0"]);
    if collision {
        git(dir, &["checkout", "-qb", "other"]);
        git(dir, &["commit", "--allow-empty", "-qm", "fix: other"]);
        git(dir, &["tag", "v1.4.1"]);
        git(dir, &["checkout", "-q", "main"]);
    }
    git(dir, &["commit", "--allow-empty", "-qm", message]);
    repo
}

fn conflict() -> tempfile::TempDir {
    tagged("semver", false, "fix: one", true)
}

#[track_caller]
fn stops(dir: &Path, args: &[&str], message: &str) {
    command(dir)
        .arg("version")
        .args(args)
        .assert()
        .code(1)
        .stdout("")
        .stderr(format!("error: {message}\n"));
}

#[track_caller]
fn warning(dir: &Path, code: &str, message: &str) {
    let doc = json(dir, &["version", "--format", "json"]);
    assert_eq!(doc["status"], "success");
    assert_eq!(doc["version"], "1.4.0");
    assert_eq!(doc["code"], 10040099);
    for field in ["next", "label", "describe"] {
        assert_eq!(doc.get(field), Some(&serde_json::Value::Null), "{field}");
    }
    assert_eq!(
        doc["diagnostics"],
        serde_json::json!([{"code":code,"severity":"warning","message":message}])
    );
}

#[test]
fn tag_stops_text() {
    let repo = conflict();
    for args in [
        &["--next"][..],
        &["--label"],
        &["--next", "--label"],
        &["--next", "--code"],
    ] {
        stops(repo.path(), args, TAG);
    }
}

#[test]
fn tag_warns_json() {
    warning(conflict().path(), "GITSTD-BUMP-PLAN", TAG);
}

#[test]
fn current_queries_ignore_tag_collision() {
    let repo = conflict();
    let dir = repo.path();
    assert_eq!(stdout(dir, &["version"]), "1.4.0\n");
    assert_eq!(stdout(dir, &["version", "--code"]), "10040099\n");
    let head = fs::read_to_string(dir.join(".git/refs/heads/main")).unwrap();
    assert_eq!(
        stdout(dir, &["version", "--describe"]),
        format!("1.4.0-dev.1+g{}\n", &head[..7])
    );
}

#[test]
fn bump_reports_same_tag() {
    command(conflict().path())
        .args(PLAN)
        .assert()
        .code(2)
        .stdout(predicates::str::contains(TAG));
}

#[test]
fn none_skips_tag() {
    let repo = tagged("semver", false, "chore: one", true);
    assert_eq!(
        stdout(repo.path(), &["version", "--next", "--label"]),
        "1.4.0\nnone\n"
    );
}

#[test]
fn patch_tag() {
    stops(
        tagged("patch", false, "fix: one", true).path(),
        &["--next"],
        TAG,
    );
}

#[test]
fn root_tag() {
    stops(
        tagged("semver", true, "fix: one", true).path(),
        &["--next"],
        TAG,
    );
}

#[test]
fn calver_tag() {
    let repo = repository("calver", false, None, "fix: one");
    let dir = repo.path();
    let next = stdout(dir, &["version", "--next"]);
    let year: u32 = next.split('.').next().unwrap().parse().unwrap();
    git(dir, &["tag", &format!("v{}.1.0", year + 1)]);
    git(dir, &["tag", &format!("v{}", next.trim())]);
    let message = TAG.replace("1.4.1", next.trim());
    stops(dir, &["--next"], &message);
    stops(dir, &["--label"], &message);
}

#[test]
fn invalid_toml() {
    let repo = tagged("semver", false, "feat: one", false);
    fs::write(repo.path().join("Cargo.toml"), BROKEN).unwrap();
    stops(repo.path(), &["--next", "--label"], FILE);
    warning(repo.path(), "GITSTD-IO-WRITE", FILE);
}

#[test]
fn none_skips_syntax() {
    let repo = tagged("semver", false, "chore: one", false);
    fs::write(repo.path().join("Cargo.toml"), BROKEN).unwrap();
    assert_eq!(
        stdout(repo.path(), &["version", "--next", "--label"]),
        "1.4.0\nnone\n"
    );
}

#[cfg(unix)]
fn unreadable(message: &str) {
    use std::os::unix::fs::PermissionsExt;
    let repo = tagged("semver", false, message, false);
    let path = repo.path().join("Cargo.toml");
    fs::write(&path, "[package]").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    let error = fs::read(&path).unwrap_err();
    let expected = format!("cannot read Cargo.toml: {error}");
    stops(repo.path(), &["--next"], &expected);
    warning(repo.path(), "GITSTD-IO-READ", &expected);
}

#[cfg(unix)]
#[test]
fn unreadable_feature() {
    unreadable("feat: one");
}

#[cfg(unix)]
#[test]
fn unreadable_none() {
    unreadable("chore: one");
}

#[track_caller]
fn agrees(dir: &Path, message: &str) {
    let bump = command(dir)
        .args(["bump", "--dry-run"])
        .assert()
        .code(2)
        .stderr(predicates::str::contains(message.to_owned()));
    let stderr = String::from_utf8_lossy(&bump.get_output().stderr);
    let error = stderr
        .lines()
        .find_map(|line| line.strip_prefix("error: "))
        .unwrap();
    stops(dir, &["--next"], error);
}

#[test]
fn invalid_json() {
    let repo = tagged("semver", false, "feat: one", false);
    fs::write(repo.path().join("package.json"), r#"{"version":"1.4.0",}"#).unwrap();
    agrees(
        repo.path(),
        "cannot write package.json: it is not a valid JSON file",
    );
}

#[cfg(unix)]
#[test]
fn symbolic_link() {
    let repo = tagged("semver", false, "fix: one", false);
    fs::write(
        repo.path().join("source"),
        "[package]\nname='demo'\nversion='1.4.0'",
    )
    .unwrap();
    std::os::unix::fs::symlink("source", repo.path().join("Cargo.toml")).unwrap();
    agrees(repo.path(), "cannot update Cargo.toml: symbolic link");
}

#[test]
fn calver_file() {
    let repo = repository("calver", false, None, "feat: one");
    git(repo.path(), &["tag", "v2020.1.0"]);
    fs::write(repo.path().join("Cargo.toml"), BROKEN).unwrap();
    agrees(repo.path(), FILE);
}

#[test]
fn root_file() {
    let repo = tagged("semver", true, "fix: one", false);
    fs::write(repo.path().join("Cargo.toml"), BROKEN).unwrap();
    agrees(repo.path(), FILE);
}

#[test]
fn calver_without_tag() {
    let repo = repository("calver", false, None, "feat: one");
    fs::write(repo.path().join("Cargo.toml"), BROKEN).unwrap();
    stops(repo.path(), &["--next"], FILE);
}

#[test]
fn file_before_tag() {
    let repo = conflict();
    fs::write(repo.path().join("Cargo.toml"), BROKEN).unwrap();
    stops(repo.path(), &["--next"], FILE);
}

#[test]
fn none_without_tag_checks_syntax() {
    let repo = repository("semver", false, None, "chore: one");
    fs::write(repo.path().join("Cargo.toml"), BROKEN).unwrap();
    stops(repo.path(), &["--next"], FILE);
}
