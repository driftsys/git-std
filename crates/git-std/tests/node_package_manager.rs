//! The package manager that `git std bump` uses in the packages of a workspace.
//!
//! Programs in place of npm, yarn and pnpm write their name and directory to a file.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use assert_cmd::Command;

const CONFIG: &str = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"crates/a\"\n";
const ROOT: &str = "{\n  \"name\": \"root\",\n  \"version\": \"3.0.0\",\n  \
    \"workspaces\": [\"crates/*\"]\n}\n";
const A: &str = "{\n  \"name\": \"a\",\n  \"version\": \"1.0.0\"\n}\n";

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

/// A repository with releases of the root and of `a`, and a feature in `a`.
fn repository(files: &[(&str, &str)]) -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    let path = repo.path();
    git(path, &["init", "--quiet"]);
    git(path, &["config", "user.name", "Test"]);
    git(path, &["config", "core.excludesFile", "/dev/null"]);
    git(path, &["config", "user.email", "test@test.com"]);
    for (name, content) in files.iter().chain(&[("crates/a/change", "new\n")]) {
        let file = path.join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, content).unwrap();
    }
    git(path, &["add", "."]);
    git(
        path,
        &[
            "commit",
            "--quiet",
            "-m",
            "chore: initialize",
            "--",
            ".",
            ":!crates/a/change",
        ],
    );
    git(path, &["tag", "v3.0.0"]);
    git(path, &["tag", "a@1.0.0"]);
    git(path, &["commit", "--quiet", "-m", "feat: add"]);
    repo
}

/// Run the bump. Returns its standard output, and a line `<tool> <directory> <command>`
/// for each call.
fn bump(repo: &Path, args: &[&str]) -> (String, String) {
    let (output, calls) = bump_output(repo, args);
    (String::from_utf8(output.stdout).unwrap(), calls)
}

fn bump_output(repo: &Path, args: &[&str]) -> (std::process::Output, String) {
    let tools = tempfile::tempdir().unwrap();
    let log = tools.path().join("log");
    for tool in ["npm", "yarn", "pnpm"] {
        let file = tools.path().join(tool);
        let script = "#!/bin/sh\ntool=${0##*/}\necho \"$tool ${PWD##*/} $1\" >> \"$TOOL_LOG\"\n\
            [ \"$1\" = install ] || exit 1\n\
            case $tool in npm) lock=package-lock.json;; yarn) lock=yarn.lock;; \
            *) lock=pnpm-lock.yaml;; esac\necho \"synced by $tool\" >> $lock\n";
        std::fs::write(&file, script).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let path = std::env::var_os("PATH").unwrap();
    let paths = std::iter::once(tools.path().to_path_buf()).chain(std::env::split_paths(&path));
    let output = Command::cargo_bin("git-std")
        .unwrap()
        .arg("bump")
        .args(args)
        .env("PATH", std::env::join_paths(paths).unwrap())
        .env("TOOL_LOG", &log)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .current_dir(repo)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let calls = std::fs::read_to_string(log).unwrap_or_default();
    (output, calls)
}

/// Release `a` in a workspace with the lock files `locks`. Returns the calls of the
/// tools, with `root` for the directory of the workspace.
fn calls_with(locks: &[&str]) -> (Vec<String>, tempfile::TempDir) {
    let mut files = vec![
        (".git-std.toml", CONFIG),
        ("package.json", ROOT),
        ("crates/a/package.json", A),
    ];
    files.extend(locks.iter().map(|lock| (*lock, "{}\n")));
    let repo = repository(&files);
    let (_, calls) = bump(repo.path(), &[]);
    let a = git(repo.path(), &["show", "HEAD:crates/a/package.json"]);
    assert!(a.contains("\"version\": \"1.1.0\""), "{a}");
    assert_eq!(git(repo.path(), &["status", "--porcelain"]), "");
    let root = repo.path().file_name().unwrap().to_str().unwrap();
    let calls = calls.lines().map(|call| call.replace(root, "root"));
    (calls.collect(), repo)
}

#[test]
fn a_package_uses_the_package_manager_of_the_nearest_lock_file() {
    for (locks, expected) in [
        (&[][..], &["npm a version", "npm root version"][..]),
        (
            &["package-lock.json"],
            &["npm a version", "npm root version", "npm root install"],
        ),
        (
            &["yarn.lock"],
            &["yarn a version", "yarn root version", "yarn root install"],
        ),
        // pnpm has no command that writes a version.
        (&["pnpm-lock.yaml"], &["pnpm root install"]),
        (
            &["pnpm-lock.yaml", "yarn.lock", "package-lock.json"],
            &["pnpm root install"],
        ),
        (
            &["yarn.lock", "package-lock.json"],
            &["yarn a version", "yarn root version", "yarn root install"],
        ),
        (
            &["crates/yarn.lock", "pnpm-lock.yaml"],
            &["yarn a version", "pnpm root install"],
        ),
        (
            &["crates/a/package-lock.json", "yarn.lock"],
            &[
                "npm a version",
                "yarn root version",
                "npm a install",
                "yarn root install",
            ],
        ),
    ] {
        let (calls, repo) = calls_with(locks);
        assert_eq!(calls, expected, "{locks:?}");
        for call in calls.iter().filter(|call| call.ends_with("root install")) {
            let tool = call.split(' ').next().unwrap();
            let lock = match tool {
                "npm" => "package-lock.json",
                "yarn" => "yarn.lock",
                _ => "pnpm-lock.yaml",
            };
            let released = git(repo.path(), &["show", &format!("HEAD:{lock}")]);
            assert_eq!(released, format!("{{}}\nsynced by {tool}\n"));
        }
    }
}

/// The workspace is in `crates`, and the root has no manifest or one without a lock.
#[test]
fn the_lock_file_of_a_workspace_in_a_subdirectory_is_synced() {
    for (root, ignored, expected) in [
        (
            Some(ROOT),
            false,
            &["yarn a version", "npm root version", "yarn crates install"][..],
        ),
        (None, false, &["yarn a version", "yarn crates install"]),
        (None, true, &["yarn a version", "yarn crates install"]),
    ] {
        let mut files = vec![
            (".git-std.toml", CONFIG),
            ("crates/a/package.json", A),
            ("crates/yarn.lock", "{}\n"),
            ("crates/package.json", "{ \"workspaces\": [\"a\"] }\n"),
        ];
        files.extend(root.map(|content| ("package.json", content)));
        files.extend(ignored.then_some((".gitignore", "yarn.lock\n")));
        let repo = repository(&files);

        let (result, calls) = bump(repo.path(), &["--format", "json"]);

        let calls: Vec<&str> = calls.lines().collect();
        let name = repo.path().file_name().unwrap().to_str().unwrap();
        let expected: Vec<String> = expected
            .iter()
            .map(|call| call.replace("root", name))
            .collect();
        assert_eq!(calls, expected);
        let result: serde_json::Value = serde_json::from_str(&result).unwrap();
        let released = if ignored {
            serde_json::json!([])
        } else {
            serde_json::json!(["crates/yarn.lock"])
        };
        assert_eq!(result["synced_locks"], released);
        assert_eq!(git(repo.path(), &["status", "--porcelain"]), "");
        let lock = std::fs::read_to_string(repo.path().join("crates/yarn.lock")).unwrap();
        assert!(lock.contains("synced by yarn"), "{lock}");
        if !ignored {
            assert_eq!(git(repo.path(), &["show", "HEAD:crates/yarn.lock"]), lock);
        }
    }
}

/// A lock file above the repository belongs to another project.
#[test]
fn a_lock_file_outside_the_repository_does_not_count() {
    let files = [(".git-std.toml", CONFIG), ("crates/a/package.json", A)];
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("yarn.lock"), "").unwrap();
    let repo = repository(&files);
    let inside = outside.path().join("repository");
    std::fs::rename(repo.path(), &inside).unwrap();
    let (_, calls) = bump(&inside, &[]);
    assert!(calls.contains("npm a version"), "{calls}");
}

/// The plan names only the lock file that the bump updates.
#[test]
fn the_plan_has_the_lock_file_of_the_package_manager() {
    for locks in [
        &["pnpm-lock.yaml", "yarn.lock", "package-lock.json"][..],
        &["yarn.lock", "package-lock.json"],
        &["package-lock.json"],
    ] {
        let mut files = vec![(".git-std.toml", ""), ("package.json", ROOT)];
        files.extend(locks.iter().map(|lock| (*lock, "{}\n")));
        let repo = repository(&files);
        let (plan, calls) = bump(repo.path(), &["--dry-run", "--format", "json"]);
        assert_eq!(calls, "");
        for (index, lock) in locks.iter().enumerate() {
            assert_eq!(plan.contains(lock), index == 0, "{lock}: {plan}");
        }
        let (result, _) = bump(repo.path(), &["--format", "json"]);
        let result: serde_json::Value = serde_json::from_str(&result).unwrap();
        assert_eq!(result["synced_locks"], serde_json::json!([locks[0]]));
    }
}

/// npm, yarn and pnpm accept these files, so the built-in update must write them.
#[test]
fn the_built_in_update_writes_each_file_that_a_package_manager_accepts() {
    let deep = format!("{}{}", "[".repeat(200), "]".repeat(200));
    for value in ["\"\\ud800\"", "1e999", &deep, "\"x\""] {
        for mark in ["", "\u{feff}"] {
            let content = format!("{mark}{{\"x\": {value}, \"version\": \"3.0.0\"}}\n");
            for lock in ["package-lock.json", "yarn.lock", "pnpm-lock.yaml"] {
                let repo = repository(&[("package.json", &content), (lock, "{}\n")]);
                bump(repo.path(), &[]);
                let released = git(repo.path(), &["show", "HEAD:package.json"]);
                assert_eq!(released, content.replace("3.0.0", "3.1.0"), "{lock}");
            }
        }
    }
}

/// Only Git is in the search path.
#[test]
fn a_missing_tool_is_reported_as_not_available() {
    let path = std::env::var_os("PATH").unwrap();
    let mut programs = std::env::split_paths(&path).map(|dir| dir.join("git"));
    let program = programs.find(|program| program.is_file()).unwrap();
    let tools = tempfile::tempdir().unwrap();
    let file = tools.path().join("git");
    let script = format!("#!/bin/sh\nexec '{}' \"$@\"\n", program.display());
    std::fs::write(&file, script).unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
    for (tool, lock) in [("npm", "package-lock.json"), ("yarn", "yarn.lock")] {
        let repo = repository(&[("package.json", ROOT), (lock, "{}\n")]);
        let output = Command::cargo_bin("git-std")
            .unwrap()
            .arg("bump")
            .env("PATH", tools.path())
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .current_dir(repo.path())
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        let error = String::from_utf8(output.stderr).unwrap();
        let message =
            format!("{tool} version not available \u{2014} using built-in version update");
        assert!(error.contains(&message), "{error}");
        let released = git(repo.path(), &["show", "HEAD:package.json"]);
        assert_eq!(released, ROOT.replace("3.0.0", "3.1.0"));
    }
}

#[test]
fn a_tool_that_fails_is_not_reported_as_missing() {
    for (tool, lock) in [("npm", "package-lock.json"), ("yarn", "yarn.lock")] {
        let repo = repository(&[("package.json", ROOT), (lock, "{}\n")]);
        let (output, _) = bump_output(repo.path(), &[]);
        let error = String::from_utf8(output.stderr).unwrap();
        let message = format!("{tool} version failed \u{2014} using built-in version update");
        assert!(error.contains(&message), "{error}");
    }
}
