//! Repositories with version files, for the tests of `git std bump`.
#![allow(dead_code)] // Each test file uses only a part.

use std::path::Path;
use std::time::{Duration, Instant};

/// Make Git ignore the configuration of the user and of the system.
pub const NO_USER_CONFIG: [(&str, &str); 2] = [
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
];

/// Make npm ignore the configuration of the user and stay offline.
const NPM: [(&str, &str); 4] = [
    ("NPM_CONFIG_USERCONFIG", "/dev/null"),
    ("NPM_CONFIG_GLOBALCONFIG", "/dev/null/none"),
    ("NPM_CONFIG_UPDATE_NOTIFIER", "false"),
    ("NPM_CONFIG_OFFLINE", "true"),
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

/// Like [`repository`], for a package in a directory `a` that has another name. A tag with
/// the name of the directory would stop the bump.
#[allow(
    dead_code,
    reason = "not every test binary that includes this module uses it"
)]
pub fn repository_without_tag_of_a(files: &[(&str, &str)]) -> tempfile::TempDir {
    let repo = repository(files);
    git(repo.path(), &["tag", "-d", "a@1.0.0"]);
    repo
}

pub fn std_command(repo: &Path, args: &[&str]) -> std::process::Output {
    assert_cmd::Command::cargo_bin("git-std")
        .unwrap()
        .args(args)
        .envs(NO_USER_CONFIG)
        .env("GIT_STD_NO_UPDATE_CHECK", "1")
        .env("CARGO_NET_OFFLINE", "true")
        .envs(NPM)
        .current_dir(repo)
        .output()
        .unwrap()
}

/// The command ends in less than 1 s. A search that follows the links does not end.
const LIMIT: Duration = Duration::from_secs(30);

/// Run `git std`. If the command does not end within [`LIMIT`], stop this process and
/// fail.
pub fn ends(repo: &Path, args: &[&str]) -> std::process::Output {
    let printed = tempfile::NamedTempFile::new().unwrap();
    let errors = tempfile::NamedTempFile::new().unwrap();
    let mut child = std::process::Command::new(assert_cmd::cargo::cargo_bin("git-std"))
        .args(args)
        .envs(NO_USER_CONFIG)
        .env("GIT_STD_NO_UPDATE_CHECK", "1")
        .current_dir(repo)
        .stdin(std::process::Stdio::null())
        .stdout(printed.reopen().unwrap())
        .stderr(errors.reopen().unwrap())
        .spawn()
        .unwrap();
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if start.elapsed() > LIMIT {
            child.kill().unwrap();
            child.wait().unwrap();
            let errors = std::fs::read_to_string(errors.path()).unwrap();
            panic!("git std {args:?} did not end within {LIMIT:?}: {errors}");
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    std::process::Output {
        status,
        stdout: std::fs::read(printed.path()).unwrap(),
        stderr: std::fs::read(errors.path()).unwrap(),
    }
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

/// Each form of the bump stops because `file` is not valid, and changes nothing.
pub fn assert_stops(repo: &Path, file: &str) {
    let format = if file.ends_with(".toml") {
        "TOML"
    } else {
        "JSON"
    };
    let message = format!("cannot write {file}: it is not a valid {format} file");
    assert_stops_with(repo, file, "GITSTD-IO-WRITE", &message);
}

/// `--stable` writes a file of a package only if a Cargo workspace of the root lists it.
pub fn assert_stops_without_stable(repo: &Path, file: &str) {
    let refs = git(repo, &["for-each-ref"]);
    for args in [&["bump"][..], &["bump", "--dry-run"]] {
        let output = std_command(repo, args);
        assert_eq!(output.status.code(), Some(2), "{file} {args:?}: {output:?}");
        let error = with_slashes(&text(&output.stderr));
        assert!(error.contains(&format!("cannot write {file}: ")), "{error}");
    }
    assert_eq!(git(repo, &["status", "--porcelain"]), "");
    assert_eq!(git(repo, &["for-each-ref"]), refs);
}

/// Each form of the bump stops with the diagnostic `code` and `expected`.
pub fn assert_stops_with(repo: &Path, file: &str, code: &str, expected: &str) {
    let state = || {
        let log = git(repo, &["log", "--all", "--format=%H %D"]);
        log + &git(repo, &["status", "--porcelain"])
    };
    let before = state();
    for args in [
        &["bump"][..],
        &["bump", "--dry-run"],
        &["bump", "--stable"],
        &["bump", "--stable", "--dry-run"],
    ] {
        let output = std_command(repo, args);
        assert_eq!(output.status.code(), Some(2), "{file} {args:?}: {output:?}");
        let error = with_slashes(&text(&output.stderr));
        assert!(error.contains(expected), "{args:?}: {error}");
        assert_eq!(state(), before, "{file} {args:?}");
    }
    for args in [
        &["bump", "--format", "json"][..],
        &["bump", "--dry-run", "--format", "json"],
    ] {
        let output = std_command(repo, args);
        assert_eq!(output.status.code(), Some(2), "{file} {args:?}: {output:?}");
        let document: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let diagnostic = &document["diagnostics"][0];
        assert_eq!(diagnostic["code"], code, "{document}");
        let message = with_slashes(diagnostic["message"].as_str().unwrap());
        assert_eq!(message, expected, "{document}");
        assert_eq!(state(), before, "{file} {args:?}");
    }
}
