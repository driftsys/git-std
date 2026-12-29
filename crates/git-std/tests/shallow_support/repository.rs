use serde_json::Value;
use std::path::Path;
use std::process::Command;
use tempfile::TempDir;

pub fn git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

fn identity(dir: &Path) {
    git(dir, &["config", "user.name", "Test"]);
    git(dir, &["config", "user.email", "test@example.com"]);
}

pub fn init() -> TempDir {
    let repo = tempfile::tempdir().unwrap();
    git(repo.path(), &["init", "-b", "main"]);
    identity(repo.path());
    repo
}

pub fn commit(dir: &Path, file: &str, message: &str) {
    std::fs::write(dir.join(file), message).unwrap();
    git(dir, &["add", "."]);
    git(dir, &["commit", "-m", message]);
}

pub fn tagged(scheme: &str) -> TempDir {
    let repo = init();
    let dir = repo.path();
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"demo\"\nversion = \"1.4.0\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join(".git-std.toml"),
        format!("scheme = \"{scheme}\"\n"),
    )
    .unwrap();
    for i in 1..=5 {
        commit(dir, "f", &format!("chore: i{i}"));
    }
    commit(dir, "f", "fix: pre");
    let tag = if scheme == "calver" {
        "v2026.12.3"
    } else {
        "v1.4.0"
    };
    git(dir, &["tag", "-a", tag, "-m", "release"]);
    repo
}

pub fn origin(scheme: &str) -> TempDir {
    let repo = tagged(scheme);
    commit(repo.path(), "f", "feat!: big");
    commit(repo.path(), "f", "chore: last");
    repo
}

pub fn clone(origin: &TempDir, args: &[&str]) -> TempDir {
    let repo = tempfile::tempdir().unwrap();
    let url = format!("file://{}", origin.path().display());
    git(repo.path(), &[&["clone"], args, &[&url, "."]].concat());
    identity(repo.path());
    repo
}

pub fn fetch_tag_alone(repo: &TempDir, tag: &str) {
    git(
        repo.path(),
        &["fetch", "--depth", "1", "origin", "tag", tag],
    );
}

pub fn bump(repo: &TempDir, args: &[&str]) -> assert_cmd::assert::Assert {
    let mut command = assert_cmd::Command::new(assert_cmd::cargo::cargo_bin!("git-std"));
    command
        .current_dir(repo.path())
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_STD_NO_UPDATE_CHECK", "1")
        .env("NO_COLOR", "1")
        .arg("bump")
        .args(args)
        .assert()
}

pub fn plan(repo: &TempDir) -> Value {
    serde_json::from_slice(
        &bump(repo, &["--dry-run", "--format", "json"])
            .success()
            .get_output()
            .stdout,
    )
    .unwrap()
}

pub fn refused(repo: &TempDir, args: &[&str], range: &str) {
    let expected = format!(
        "error: the history {range} is not complete\n  \
         hint: this clone is shallow, so tags and commits can be missing: \
         fetch them with git fetch --unshallow --tags\n"
    );
    bump(repo, args).code(1).stdout("").stderr(expected);
}

pub fn tagged_monorepo() -> TempDir {
    let source = init();
    let dir = source.path();
    std::fs::write(
        dir.join(".git-std.toml"),
        "monorepo = true\n[[packages]]\nname = \"core\"\npath = \"core\"\n",
    )
    .unwrap();
    std::fs::create_dir(dir.join("core")).unwrap();
    commit(dir, "core/f", "chore: initial");
    commit(dir, "core/f", "fix: pre");
    git(dir, &["tag", "-a", "core@1.0.0", "-m", "release"]);
    commit(dir, "core/f", "feat: core");
    commit(dir, "f", "chore: root");
    git(dir, &["tag", "-a", "v1.4.0", "-m", "release"]);
    commit(dir, "core/f", "fix: recent");
    commit(dir, "f", "chore: last");
    source
}

pub fn run(dir: &Path, args: &[&str]) -> assert_cmd::assert::Assert {
    assert_cmd::Command::new(assert_cmd::cargo::cargo_bin!("git-std"))
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_STD_NO_UPDATE_CHECK", "1")
        .env("NO_COLOR", "1")
        .args(args)
        .assert()
}

pub fn compare(source: &TempDir, repo: &TempDir, args: &[&str]) {
    let full = run(source.path(), args).success();
    let expected = full.get_output();
    run(repo.path(), args)
        .success()
        .stdout(expected.stdout.clone())
        .stderr(expected.stderr.clone());
}
