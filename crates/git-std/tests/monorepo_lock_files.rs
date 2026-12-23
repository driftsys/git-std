//! Lock files that `git std bump` releases in monorepo mode.

mod monorepo_support;

use monorepo_support::{
    BOTH, CARGO_A, CARGO_ROOT, bump, bump_output, cargo, git, repository, versions,
};

/// A calver package gets a version for any commit, the root does not.
const CALVER_A: &str = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"crates/a\"\n\
    scheme = \"calver\"\n";

#[test]
fn the_cargo_lock_file_is_synced_without_a_new_root_version() {
    let no_entries = CARGO_ROOT.split("[workspace.dependencies]").next().unwrap();
    for root in [CARGO_ROOT, no_entries] {
        let files = cargo(&[(".git-std.toml", CALVER_A), ("Cargo.toml", root)]);
        let repo = repository(&files, "chore: change", &BOTH);
        let path = repo.path();

        let printed = bump(path, &[]);

        assert_eq!(git(path, &["tag", "--list", "v*"]), "v3.0.0\n");
        let a = versions(path, "crates/a/Cargo.toml").remove(0);
        assert_ne!(a, "version = \"1.0.0\"");
        let locked = versions(path, "Cargo.lock");
        assert_eq!(locked, [a.as_str(), "version = \"2.0.0\""]);
        assert_eq!(git(path, &["status", "--porcelain"]), "");
        assert!(printed.contains("Cargo.lock"), "{printed}");
    }
}

#[test]
fn the_npm_lock_file_is_synced_and_released() {
    let root = "{\n  \"name\": \"root\",\n  \"version\": \"3.0.0\",\n  \
        \"workspaces\": [\"crates/a\"]\n}\n";
    let lock = "{\n  \"name\": \"root\",\n  \"version\": \"3.0.0\",\n  \
        \"lockfileVersion\": 3,\n  \"requires\": true,\n  \"packages\": {\n    \"\": {\n      \
        \"name\": \"root\",\n      \"version\": \"3.0.0\",\n      \
        \"workspaces\": [\"crates/a\"]\n    },\n    \"crates/a\": {\n      \
        \"version\": \"1.0.0\"\n    },\n    \"node_modules/a\": {\n      \
        \"resolved\": \"crates/a\",\n      \"link\": true\n    }\n  }\n}\n";
    let files = [
        (".git-std.toml", CALVER_A),
        (".gitignore", "node_modules\n"),
        ("package.json", root),
        ("package-lock.json", lock),
        (
            "crates/a/package.json",
            "{\n  \"name\": \"a\",\n  \"version\": \"1.0.0\"\n}\n",
        ),
    ];
    let repo = repository(&files, "chore: change", &["crates/a/change"]);
    let path = repo.path();

    bump(path, &[]);

    let a = versions(path, "crates/a/package.json").remove(0);
    assert_ne!(a, "\"version\": \"1.0.0\"");
    let locked = versions(path, "package-lock.json");
    assert!(locked.contains(&a), "{a}: {locked:?}");
    assert_eq!(git(path, &["status", "--porcelain"]), "");
}

/// The package is a workspace of its own, outside the one in the root.
#[test]
fn a_lock_file_in_a_package_directory_is_released() {
    let config = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"./svc/a\"\n";
    let manifest = format!("{CARGO_A}\n[workspace]\n");
    let lock = "version = 4\n\n[[package]]\nname = \"a\"\nversion = \"1.0.0\"\n";
    let files = cargo(&[
        (".git-std.toml", config),
        ("svc/a/Cargo.toml", &manifest),
        ("svc/a/Cargo.lock", lock),
        ("svc/a/src/lib.rs", ""),
    ]);
    let repo = repository(&files, "feat: add", &["svc/a/change"]);
    let path = repo.path();

    let output = bump_output(path, &["--format", "json"]);

    let result: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        result["synced_locks"],
        serde_json::json!(["svc/a/Cargo.lock", "Cargo.lock"])
    );
    assert_eq!(versions(path, "svc/a/Cargo.lock"), ["version = \"1.1.0\""]);
    assert_eq!(git(path, &["status", "--porcelain"]), "");
}

#[test]
fn a_failed_sync_is_reported_once() {
    let broken = format!("{CARGO_A}\n[dependencies]\nx = {{ path = \"../missing\" }}\n");
    let files = cargo(&[("crates/a/Cargo.toml", &broken)]);
    let repo = repository(&files, "feat: add", &BOTH);

    let printed = bump(repo.path(), &[]);

    let failures = printed.matches("Cargo.lock sync failed").count();
    assert_eq!(failures, 1, "{printed}");
}

/// Only a Cargo package changes, so nothing else is synced.
#[test]
fn the_lock_file_of_another_ecosystem_is_left_alone() {
    let lock = "{ \"lockfileVersion\": 3 }\n";
    let files = cargo(&[
        (".git-std.toml", CALVER_A),
        ("package.json", "{ \"name\": \"root\" }\n"),
        ("package-lock.json", lock),
    ]);
    let repo = repository(&files, "chore: change", &BOTH);

    bump(repo.path(), &[]);

    let released = git(repo.path(), &["show", "HEAD:package-lock.json"]);
    assert_eq!(released, lock);
    assert_eq!(git(repo.path(), &["status", "--porcelain"]), "");
}
