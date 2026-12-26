//! The lock file of a Python project in the plan of a bump.

use std::path::Path;

use assert_cmd::Command;

fn git(path: &Path, args: &[&str]) {
    let output = std::process::Command::new("git")
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .current_dir(path)
        .output()
        .unwrap();
    assert!(output.status.success(), "{args:?}: {output:?}");
}

/// The lock files in the plan of a Python project with `locks`.
fn planned_locks(locks: &[&str]) -> serde_json::Value {
    let repo = tempfile::tempdir().unwrap();
    let path = repo.path();
    git(path, &["init", "--quiet"]);
    git(path, &["config", "user.name", "Test"]);
    git(path, &["config", "user.email", "test@test.com"]);
    git(path, &["config", "core.excludesFile", "/dev/null"]);
    for (name, content) in [(
        "pyproject.toml",
        "[project]\nname = \"a\"\nversion = \"1.0.0\"\n",
    )]
    .into_iter()
    .chain(locks.iter().map(|lock| (*lock, "\n")))
    {
        std::fs::write(path.join(name), content).unwrap();
    }
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", "feat: add"]);

    let output = Command::cargo_bin("git-std")
        .unwrap()
        .args(["bump", "--dry-run", "--format", "json"])
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .current_dir(path)
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let plan: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    plan["synced_locks"].clone()
}

/// The bump syncs only `uv.lock` if there is also a `poetry.lock`.
#[test]
fn the_plan_has_only_the_lock_file_of_uv() {
    let locks = planned_locks(&["uv.lock", "poetry.lock"]);
    assert_eq!(locks, serde_json::json!(["uv.lock"]));
}

#[test]
fn the_plan_has_the_lock_file_of_poetry() {
    let locks = planned_locks(&["poetry.lock"]);
    assert_eq!(locks, serde_json::json!(["poetry.lock"]));
}
