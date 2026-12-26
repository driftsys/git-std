//! Node lock files with and without a `package.json`, and the messages about lock files
//! in subdirectories.
//!
//! The stand-ins for npm and yarn do without a `package.json` what these tools do.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use assert_cmd::Command;

const CONFIG: &str = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"web/a\"\n";
const PACKAGE: &str = "{\n  \"name\": \"a\",\n  \"version\": \"1.0.0\"\n}\n";
/// npm writes the lock file next to the nearest `package.json`, also above the
/// repository.
const NPM: &str = "[ \"$1\" = install ] || exit 1\n\
    while [ ! -f package.json ] && [ \"$PWD\" != / ]; do cd ..; done\n\
    echo 'synced by npm' > package-lock.json\n";
/// yarn empties the lock file if there is no `package.json`.
const YARN: &str = "[ \"$1\" = install ] || exit 1\n\
    if [ -f package.json ]; then echo 'synced by yarn' >> yarn.lock; else : > yarn.lock; fi\n";

fn git(path: &Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .current_dir(path)
        .output()
        .unwrap();
    assert!(output.status.success(), "{args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap()
}

/// Create a repository in `path` with `files`, and a feature in the package `a`.
fn repository(path: &Path, files: &[(&str, &str)]) {
    let write = |name: &str, content: &str| {
        let file = path.join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, content).unwrap();
    };
    std::fs::create_dir_all(path).unwrap();
    git(path, &["init", "--quiet"]);
    git(path, &["config", "user.name", "Test"]);
    git(path, &["config", "user.email", "test@test.com"]);
    git(path, &["config", "core.excludesFile", "/dev/null"]);
    for (name, content) in files {
        write(name, content);
    }
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", "chore: initialize"]);
    git(path, &["tag", "a@1.0.0"]);
    write("web/a/change", "new\n");
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", "feat: add"]);
}

/// The directory for the stand-ins, with a link to `git`.
fn tools(stand_ins: &[(&str, &str)]) -> tempfile::TempDir {
    let tools = tempfile::tempdir().unwrap();
    for (tool, body) in stand_ins {
        let file = tools.path().join(tool);
        std::fs::write(&file, format!("#!/bin/sh\n{body}")).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let path = std::env::var_os("PATH").unwrap();
    let mut programs = std::env::split_paths(&path).map(|dir| dir.join("git"));
    let program = programs.find(|program| program.is_file()).unwrap();
    std::os::unix::fs::symlink(program, tools.path().join("git")).unwrap();
    tools
}

/// Bump with `path` as `PATH`. Returns the JSON result and what the user sees.
fn bump(repo: &Path, path: &[&Path]) -> (serde_json::Value, String) {
    let output = Command::cargo_bin("git-std")
        .unwrap()
        .args(["bump", "--format", "json", "--skip-changelog"])
        .env("PATH", std::env::join_paths(path).unwrap())
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("CARGO_NET_OFFLINE", "true")
        .current_dir(repo)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    (
        serde_json::from_slice(&output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

/// Bump with the stand-ins in front of the programs of the system.
fn bump_with(repo: &Path, stand_ins: &[(&str, &str)]) -> (serde_json::Value, String) {
    let tools = tools(stand_ins);
    bump(
        repo,
        &[tools.path(), Path::new("/usr/bin"), Path::new("/bin")],
    )
}

#[test]
fn a_root_lock_file_without_a_manifest_is_left_alone() {
    for lock in ["package-lock.json", "yarn.lock"] {
        let outside = tempfile::tempdir().unwrap();
        let above = outside.path().join("package.json");
        std::fs::write(&above, "{}\n").unwrap();
        let repo = outside.path().join("repo");
        let files = [
            (".git-std.toml", CONFIG),
            ("web/a/package.json", PACKAGE),
            (lock, "{}\n"),
        ];
        repository(&repo, &files);

        let (result, printed) = bump_with(&repo, &[("npm", NPM), ("yarn", YARN)]);

        assert_eq!(result["synced_locks"], serde_json::json!([]), "{printed}");
        assert_eq!(std::fs::read_to_string(repo.join(lock)).unwrap(), "{}\n");
        assert_eq!(std::fs::read_to_string(&above).unwrap(), "{}\n");
        assert!(!outside.path().join("package-lock.json").exists());
        assert_eq!(git(&repo, &["status", "--porcelain"]), "");
    }
}

#[test]
fn the_search_continues_above_a_lock_file_without_a_manifest() {
    let repo = tempfile::tempdir().unwrap();
    let files = [
        (".git-std.toml", CONFIG),
        ("package.json", "{ \"workspaces\": [\"web/a\"] }\n"),
        ("package-lock.json", "{}\n"),
        ("web/package-lock.json", "{}\n"),
        ("web/a/package.json", PACKAGE),
    ];
    repository(repo.path(), &files);

    let (result, printed) = bump_with(repo.path(), &[("npm", NPM)]);

    let expected = serde_json::json!(["package-lock.json"]);
    assert_eq!(result["synced_locks"], expected, "{printed}");
    assert!(!printed.contains("web/package-lock.json"), "{printed}");
    let released = git(repo.path(), &["show", "HEAD:package-lock.json"]);
    assert_eq!(released, "synced by npm\n");
}

const WEB: [(&str, &str); 3] = [
    (".git-std.toml", CONFIG),
    ("web/package.json", "{ \"workspaces\": [\"a\"] }\n"),
    ("web/a/package.json", PACKAGE),
];

#[test]
fn a_message_names_a_nested_lock_file_from_the_root() {
    let synced = "Synced:              web/yarn.lock";
    let failed = "web/yarn.lock sync failed (exit 1)";
    for (yarn, message) in [(YARN, synced), ("exit 1\n", failed)] {
        let repo = tempfile::tempdir().unwrap();
        let mut files = WEB.to_vec();
        files.push(("web/yarn.lock", "{}\n"));
        repository(repo.path(), &files);

        let (_, printed) = bump_with(repo.path(), &[("yarn", yarn)]);

        assert!(printed.contains(message), "{printed}");
    }
}

#[test]
fn a_message_says_where_to_run_a_missing_tool() {
    let repo = tempfile::tempdir().unwrap();
    let mut files = WEB.to_vec();
    files.push(("web/pnpm-lock.yaml", "{}\n"));
    repository(repo.path(), &files);
    let tools = tools(&[]);

    let (_, printed) = bump(repo.path(), &[tools.path()]);

    let message = "web/pnpm-lock.yaml not synced \u{2014} run \
        'pnpm install --lockfile-only' in web/";
    assert!(printed.contains(message), "{printed}");
}

#[test]
fn a_message_names_a_nested_cargo_lock_file_from_the_root() {
    let repo = tempfile::tempdir().unwrap();
    let manifest = "[package]\nname = \"a\"\nversion = \"1.0.0\"\n\
        [dependencies]\nx = { path = \"../missing\" }\n[workspace]\n";
    let files = [
        (".git-std.toml", CONFIG),
        ("web/a/Cargo.toml", manifest),
        ("web/a/Cargo.lock", "version = 4\n"),
        ("web/a/src/lib.rs", ""),
    ];
    repository(repo.path(), &files);
    let path = std::env::var_os("PATH").unwrap();
    let path: Vec<_> = std::env::split_paths(&path).collect();
    let path: Vec<&Path> = path.iter().map(|dir| dir.as_path()).collect();

    let (_, printed) = bump(repo.path(), &path);

    assert!(
        printed.contains("web/a/Cargo.lock sync failed"),
        "{printed}"
    );
}
