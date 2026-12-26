//! Repositories with version files, for the tests of `git std bump`.
#![allow(dead_code)] // Each test file uses only a part.

use std::path::Path;

/// Make Git ignore the configuration of the user and of the system.
pub const NO_USER_CONFIG: [(&str, &str); 2] = [
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
];

pub const WORKSPACE: &str = "[workspace]\nmembers = [\"m\", \"n\"]\n\
    [workspace.package]\nversion = \"1.0.0\"\n";
pub const INHERITED: &str = "[package]\nname = \"m\"\nversion.workspace = true\n";
pub const PACKAGE: &str = "[package]\nname = \"n\"\nversion = \"1.0.0\"\n";

pub fn git(path: &Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .args(args)
        .envs(NO_USER_CONFIG)
        .current_dir(path)
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap()
}

/// A repository with `files` and the release 1.0.0, and a new commit in `a` and `m`.
pub fn repository(files: &[(&str, &str)]) -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    let path = repo.path();
    git(path, &["init", "--quiet", "--initial-branch=main"]);
    git(path, &["config", "user.name", "Test"]);
    git(path, &["config", "user.email", "test@test.com"]);
    git(path, &["config", "core.excludesFile", "/dev/null"]);
    git(path, &["config", "core.attributesFile", "/dev/null"]);
    for name in ["a", "m", "n"] {
        std::fs::create_dir(path.join(name)).unwrap();
    }
    for (name, content) in files {
        let file = path.join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, content).unwrap();
    }
    git(path, &["add", "."]);
    git(
        path,
        &["commit", "--quiet", "--allow-empty", "-m", "feat: add"],
    );
    for tag in ["v1.0.0", "a@1.0.0", "m@1.0.0"] {
        git(path, &["tag", tag]);
    }
    std::fs::write(path.join("a/change"), "new").unwrap();
    std::fs::write(path.join("m/change"), "new").unwrap();
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", "feat: change"]);
    repo
}

pub fn std_command(repo: &Path, args: &[&str]) -> std::process::Output {
    assert_cmd::Command::cargo_bin("git-std")
        .unwrap()
        .args(args)
        .envs(NO_USER_CONFIG)
        .env("GIT_STD_NO_UPDATE_CHECK", "1")
        .env("CARGO_NET_OFFLINE", "true")
        .current_dir(repo)
        .output()
        .unwrap()
}

pub fn succeeds(repo: &Path, args: &[&str]) -> std::process::Output {
    let output = std_command(repo, args);
    assert!(output.status.success(), "{args:?}: {output:?}");
    output
}

/// The content in the release commit.
pub fn released(repo: &Path, file: &str) -> String {
    assert_eq!(git(repo, &["status", "--porcelain"]), "", "{file}");
    git(repo, &["show", &format!("HEAD:{file}")])
}

pub fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}

/// `printed` with the separator `/` in each path. In JSON, a `\` is written twice.
pub fn with_slashes(printed: &str) -> String {
    printed.replace("\\\\", "/").replace('\\', "/")
}

/// The plan has the hash of `file` after the bump.
pub fn assert_exact_hash(repo: &Path, plan: &[u8], file: &str) {
    use sha2::Digest;
    let plan: serde_json::Value = serde_json::from_slice(plan).unwrap();
    let find = |value: &serde_json::Value| value["target"] == *file;
    let effects = plan["effects"].as_array().unwrap();
    let effect = effects.iter().find(|effect| find(effect)).unwrap();
    assert_eq!(effect["fidelity"], "exact", "{effect}");
    let digest = sha2::Sha256::digest(std::fs::read(repo.join(file)).unwrap());
    let hash: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    let planned = effect["after_sha256"].as_str().unwrap();
    assert!(planned.ends_with(&hash), "{effect}");
}
