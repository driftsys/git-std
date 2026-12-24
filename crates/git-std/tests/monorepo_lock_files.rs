//! Lock files that `git std bump` releases in monorepo mode.

mod monorepo_support;

use monorepo_support::{
    BOTH, CARGO_A, CARGO_B, CARGO_ROOT, bump, bump_output, cargo, git, repository, versions,
};

/// A calver package gets a version for any commit, the root does not.
const CALVER_A: &str = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"crates/a\"\n\
    scheme = \"calver\"\n";

#[test]
fn the_cargo_lock_file_is_synced_without_a_new_root_version() {
    // With entries, the sync fails unless they are written before it.
    let depends = format!("{CARGO_B}\n[dependencies]\na.workspace = true\n");
    let no_entries = CARGO_ROOT.split("[workspace.dependencies]").next().unwrap();
    for (root, b) in [(CARGO_ROOT, depends.as_str()), (no_entries, CARGO_B)] {
        let files = cargo(&[
            (".git-std.toml", CALVER_A),
            ("Cargo.toml", root),
            ("crates/b/Cargo.toml", b),
        ]);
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

    let output = bump_output(repo.path(), &["--format", "json"]);

    let printed = String::from_utf8(output.stderr).unwrap();
    let failures = printed.matches("Cargo.lock sync failed").count();
    assert_eq!(failures, 1, "{printed}");
    let result: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(result["synced_locks"], serde_json::json!([]));
}

/// The Cargo package `a` and the npm package `n` share the root, in which only
/// the lock files hold versions.
fn cargo_and_npm() -> Vec<(&'static str, &'static str)> {
    cargo(&[
        (
            ".git-std.toml",
            "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"crates/a\"\n\
             scheme = \"calver\"\n[[packages]]\nname = \"n\"\npath = \"web/n\"\n",
        ),
        (".gitignore", "node_modules\n"),
        ("package.json", "{ \"workspaces\": [\"web/n\"] }\n"),
        (
            "package-lock.json",
            "{ \"lockfileVersion\": 3, \"packages\": { \"\": { \"workspaces\": [\"web/n\"] }, \
             \"web/n\": { \"name\": \"n\", \"version\": \"1.0.0\" } } }\n",
        ),
        (
            "web/n/package.json",
            "{\n  \"name\": \"n\",\n  \"version\": \"1.0.0\"\n}\n",
        ),
    ])
}

/// Only the Cargo package changes, so nothing else is synced.
#[test]
fn the_lock_file_of_another_ecosystem_is_left_alone() {
    let repo = repository(&cargo_and_npm(), "chore: change", &["crates/a/change"]);
    let path = repo.path();
    let before = git(path, &["show", "HEAD:package-lock.json"]);

    let printed = bump(path, &[]);

    assert_eq!(git(path, &["show", "HEAD:package-lock.json"]), before);
    assert!(!printed.contains("package-lock.json"), "{printed}");
    assert_eq!(git(path, &["status", "--porcelain"]), "");
}

#[test]
fn the_root_lock_files_of_all_changed_packages_are_synced() {
    let changed = ["crates/a/change", "web/n/change"];
    let repo = repository(&cargo_and_npm(), "feat: add", &changed);
    let path = repo.path();
    git(path, &["tag", "n@1.0.0", "HEAD~1"]);

    let output = bump_output(path, &["--format", "json"]);

    let result: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        result["synced_locks"],
        serde_json::json!(["Cargo.lock", "package-lock.json"])
    );
    let a = versions(path, "crates/a/Cargo.toml").remove(0);
    assert_ne!(a, "version = \"1.0.0\"");
    assert!(versions(path, "Cargo.lock").contains(&a));
    let npm = versions(path, "package-lock.json");
    assert!(
        npm.contains(&"\"version\": \"1.1.0\"".to_string()),
        "{npm:?}"
    );
}

/// `a` is a workspace of its own and comes before `b`, on which it depends.
#[test]
fn a_package_lock_file_has_the_versions_of_later_packages() {
    let config = "monorepo = true\n\
        [[packages]]\nname = \"a\"\npath = \"svc/a\"\n\
        [[packages]]\nname = \"b\"\npath = \"crates/b\"\n";
    let manifest =
        format!("{CARGO_A}\n[dependencies]\nb = {{ path = \"../../crates/b\" }}\n\n[workspace]\n");
    let lock = "version = 4\n\n[[package]]\nname = \"a\"\nversion = \"1.0.0\"\n\
        dependencies = [\n \"b\",\n]\n\n[[package]]\nname = \"b\"\nversion = \"2.0.0\"\n";
    let files = cargo(&[
        (".git-std.toml", config),
        ("svc/a/Cargo.toml", &manifest),
        ("svc/a/Cargo.lock", lock),
        ("svc/a/src/lib.rs", ""),
    ]);
    let repo = repository(&files, "feat: add", &["svc/a/change", "crates/b/change"]);
    let path = repo.path();

    bump(path, &[]);

    assert_eq!(
        versions(path, "svc/a/Cargo.lock"),
        ["version = \"1.1.0\"", "version = \"2.1.0\""]
    );
    assert_eq!(git(path, &["status", "--porcelain"]), "");
}

/// The configuration writes the version of the root into the member `x`. No
/// package gets a new version.
#[test]
fn the_root_lock_file_has_the_versions_of_custom_files() {
    let config = "monorepo = true\n[[version_files]]\npath = \"tools/x/Cargo.toml\"\n\
        regex = '(?m)^version = \"([^\"]+)\"'\n";
    let root = "[workspace]\nmembers = [\"crates/*\", \"tools/x\"]\nresolver = \"2\"\n";
    let x = "[package]\nname = \"x\"\nversion = \"3.0.0\"\nedition = \"2021\"\npublish = false\n";
    let files = cargo(&[
        (".git-std.toml", config),
        ("Cargo.toml", root),
        ("tools/x/Cargo.toml", x),
        ("tools/x/src/lib.rs", ""),
    ]);
    let repo = repository(&files, "feat: add", &["change"]);
    let path = repo.path();

    bump(path, &[]);

    let released = versions(path, "tools/x/Cargo.toml").remove(0);
    assert_eq!(released, "version = \"3.1.0\"");
    assert!(versions(path, "Cargo.lock").contains(&released));
}

#[test]
fn ignored_lock_files_are_synced_but_not_released() {
    let config = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"svc/a\"\n";
    let manifest = format!("{CARGO_A}\n[workspace]\n");
    let lock = "version = 4\n\n[[package]]\nname = \"a\"\nversion = \"1.0.0\"\n";
    let files = cargo(&[
        (".git-std.toml", config),
        (".gitignore", "Cargo.lock\n"),
        ("svc/a/Cargo.toml", &manifest),
        ("svc/a/Cargo.lock", lock),
        ("svc/a/src/lib.rs", ""),
    ]);
    let repo = repository(&files, "feat: add", &["svc/a/change"]);
    let path = repo.path();

    bump(path, &[]);

    let synced = std::fs::read_to_string(path.join("svc/a/Cargo.lock")).unwrap();
    assert!(synced.contains("version = \"1.1.0\""), "{synced}");
    assert_eq!(git(path, &["ls-files", "*Cargo.lock"]), "");
    assert_eq!(git(path, &["status", "--porcelain"]), "");
}

#[test]
fn the_lock_file_of_a_package_in_the_root_is_listed_once() {
    let config = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \".\"\n";
    let files = cargo(&[
        (".git-std.toml", config),
        ("Cargo.toml", CARGO_A),
        ("src/lib.rs", ""),
    ]);
    let repo = repository(&files, "feat: add", &["change"]);

    let output = bump_output(repo.path(), &["--format", "json"]);

    let result: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(result["synced_locks"], serde_json::json!(["Cargo.lock"]));
}

#[test]
fn a_failed_sync_of_a_package_in_the_root_is_reported_once() {
    let config = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \".\"\n";
    let broken = format!("{CARGO_A}\n[dependencies]\nx = {{ path = \"missing\" }}\n");
    let files = cargo(&[
        (".git-std.toml", config),
        ("Cargo.toml", &broken),
        ("src/lib.rs", ""),
    ]);
    let repo = repository(&files, "feat: add", &["change"]);

    let printed = bump(repo.path(), &[]);

    let failures = printed.matches("Cargo.lock sync failed").count();
    assert_eq!(failures, 1, "{printed}");
}

/// The manifest is not directly in the directory of the package.
#[test]
fn a_nested_manifest_of_a_package_syncs_the_root_lock_file() {
    let config = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"svc/a\"\n\
        scheme = \"calver\"\n[[packages.version_files]]\npath = \"rust/Cargo.toml\"\n\
        regex = '(?m)^version = \"([^\"]+)\"'\n";
    let root = "[workspace]\nmembers = [\"svc/a/rust\", \"crates/b\"]\nresolver = \"2\"\n";
    let files = cargo(&[
        (".git-std.toml", config),
        ("Cargo.toml", root),
        ("svc/a/rust/Cargo.toml", CARGO_A),
        ("svc/a/rust/src/lib.rs", ""),
    ]);
    let repo = repository(&files, "chore: change", &["svc/a/change"]);
    let path = repo.path();

    bump(path, &[]);

    let a = versions(path, "svc/a/rust/Cargo.toml").remove(0);
    assert_ne!(a, "version = \"1.0.0\"");
    assert_eq!(
        versions(path, "Cargo.lock"),
        [a.as_str(), "version = \"2.0.0\""]
    );
}
