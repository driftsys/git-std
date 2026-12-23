//! Versions that `git std bump` writes in monorepo mode, when the root and the
//! packages have different versions.

use std::path::Path;

use assert_cmd::Command;

/// Make Git ignore the configuration of the user and of the system.
const NO_USER_CONFIG: [(&str, &str); 2] = [
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
];

const BOTH: [&str; 2] = ["crates/a/change", "crates/b/change"];

fn git(path: &Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .args(args)
        .envs(NO_USER_CONFIG)
        .current_dir(path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

/// Create a repository with `files`, the root at version 3.0.0, the package `a`
/// at 1.0.0 and `b` at 2.0.0, and one new commit that changes `changed`.
fn repository(files: &[(&str, &str)], commit: &str, changed: &[&str]) -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    let path = repo.path();
    let write = |name: &str, content: &str| {
        let file = path.join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, content).unwrap();
    };
    git(path, &["init", "--quiet", "--initial-branch=main"]);
    git(path, &["config", "user.name", "Test"]);
    git(path, &["config", "user.email", "test@test.com"]);
    write(".git-std.toml", "monorepo = true\n");
    for (name, content) in files {
        write(name, content);
    }
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", "chore: initialize"]);
    for tag in ["v3.0.0", "a@1.0.0", "b@2.0.0"] {
        git(path, &["tag", tag]);
    }
    for name in changed {
        write(name, "new\n");
    }
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", commit]);
    repo
}

const CARGO_ROOT: &str = "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"2\"\n\n\
    [workspace.dependencies]\n\
    a = { path = \"crates/a\", version = \"1.0.0\" }\n\
    b = { path = \"crates/b\", version = \"2.0.0\" }\n";
const CARGO_A: &str = "[package]\nname = \"a\"\nversion = \"1.0.0\"\nedition = \"2021\"\n";
const CARGO_B: &str = "[package]\nname = \"b\"\nversion = \"2.0.0\"\nedition = \"2021\"\n";
const CARGO_LOCK: &str = "version = 4\n\n[[package]]\nname = \"a\"\nversion = \"1.0.0\"\n\n\
    [[package]]\nname = \"b\"\nversion = \"2.0.0\"\n";

/// The files of a Cargo workspace, with `replaced` in place of the default
/// content or in addition to it.
fn cargo<'a>(replaced: &[(&'a str, &'a str)]) -> Vec<(&'a str, &'a str)> {
    let mut files = std::collections::BTreeMap::from([
        ("Cargo.toml", CARGO_ROOT),
        ("Cargo.lock", CARGO_LOCK),
        ("crates/a/Cargo.toml", CARGO_A),
        ("crates/b/Cargo.toml", CARGO_B),
        ("crates/a/src/lib.rs", ""),
        ("crates/b/src/lib.rs", ""),
    ]);
    files.extend(replaced.iter().copied());
    files.into_iter().collect()
}

/// Bump, check that it succeeds, and return what it printed for the user.
fn bump(repo: &Path, args: &[&str]) -> String {
    let output = Command::cargo_bin("git-std")
        .unwrap()
        .arg("bump")
        .args(args)
        .envs(NO_USER_CONFIG)
        .env("CARGO_NET_OFFLINE", "true")
        .current_dir(repo)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    String::from_utf8(output.stderr).unwrap()
}

/// The lines with a version in a file of the release commit.
fn versions(repo: &Path, file: &str) -> Vec<String> {
    git(repo, &["show", &format!("HEAD:{file}")])
        .lines()
        .filter(|line| line.contains("version") && !line.starts_with("version = 4"))
        .map(|line| line.trim().trim_end_matches(',').to_string())
        .collect()
}

#[test]
fn each_package_gets_the_version_of_its_tag() {
    let repo = repository(&cargo(&[]), "feat: add", &BOTH);
    let path = repo.path();

    bump(path, &[]);

    let tags = git(path, &["tag", "--points-at", "HEAD"]);
    assert_eq!(tags, "a@1.1.0\nb@2.1.0\nv3.1.0\n");
    let (a, b) = ("version = \"1.1.0\"", "version = \"2.1.0\"");
    assert_eq!(versions(path, "crates/a/Cargo.toml"), [a]);
    assert_eq!(versions(path, "crates/b/Cargo.toml"), [b]);
    assert_eq!(versions(path, "Cargo.lock"), [a, b]);
    assert_eq!(
        versions(path, "Cargo.toml"),
        [
            "a = { path = \"crates/a\", version = \"1.1.0\" }",
            "b = { path = \"crates/b\", version = \"2.1.0\" }"
        ]
    );
    assert_eq!(git(path, &["status", "--porcelain"]), "");
}

/// The root manifest does not change here, but the lock file must.
#[test]
fn the_lock_file_is_synced_without_dependency_entries() {
    let root = CARGO_ROOT.split("[workspace.dependencies]").next().unwrap();
    let files = cargo(&[("Cargo.toml", root)]);
    let repo = repository(&files, "feat: add", &BOTH);
    let path = repo.path();

    bump(path, &[]);

    let locked = versions(path, "Cargo.lock");
    assert_eq!(locked, ["version = \"1.1.0\"", "version = \"2.1.0\""]);
    assert_eq!(git(path, &["status", "--porcelain"]), "");
}

#[test]
fn a_package_without_a_new_version_keeps_its_version() {
    let cases: [(&[&str], &[&str], &str, &str); 3] = [
        (&["README.md"], &[], "1.0.0", "2.0.0"),
        (&["crates/a/change"], &[], "1.1.0", "2.0.0"),
        (&BOTH, &["--package", "b"], "1.0.0", "2.1.0"),
    ];
    for (changed, args, a, b) in cases {
        let repo = repository(&cargo(&[]), "feat: add", changed);
        let path = repo.path();

        bump(path, args);

        assert_eq!(git(path, &["tag", "--list", "v3.1.0"]), "v3.1.0\n");
        for (name, version) in [("a", a), ("b", b)] {
            let line = format!("version = \"{version}\"");
            let manifest = format!("crates/{name}/Cargo.toml");
            assert_eq!(versions(path, &manifest), [line.as_str()], "{changed:?}");
            let entry = format!("{name} = {{ path = \"crates/{name}\", {line} }}");
            let root = versions(path, "Cargo.toml");
            assert!(root.contains(&entry), "{changed:?}: {root:?}");
        }
    }
}

#[test]
fn a_package_that_inherits_its_version_follows_the_root() {
    let root = CARGO_ROOT.replace("\"2.0.0\"", "\"3.0.0\"")
        + "\n[workspace.package]\nversion = \"3.0.0\"\n";
    let b = CARGO_B.replace("version = \"2.0.0\"", "version.workspace = true");
    let files = cargo(&[("Cargo.toml", &root), ("crates/b/Cargo.toml", &b)]);
    let repo = repository(&files, "feat: add", &BOTH);
    let path = repo.path();

    bump(path, &[]);

    let inherited = versions(path, "crates/b/Cargo.toml");
    assert_eq!(inherited, ["version.workspace = true"]);
    assert_eq!(
        versions(path, "Cargo.toml"),
        [
            "a = { path = \"crates/a\", version = \"1.1.0\" }",
            "b = { path = \"crates/b\", version = \"3.1.0\" }",
            "version = \"3.1.0\""
        ]
    );
}

/// Only `a` is listed in `[[packages]]`, so nothing else gives `b` a version.
#[test]
fn a_member_that_is_not_a_package_follows_the_root() {
    let config = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"./crates/a\"\n";
    let files = cargo(&[(".git-std.toml", config)]);
    let repo = repository(&files, "feat: add", &BOTH);
    let path = repo.path();

    bump(path, &[]);

    let a = versions(path, "crates/a/Cargo.toml");
    assert_eq!(a, ["version = \"1.1.0\""]);
    let b = versions(path, "crates/b/Cargo.toml");
    assert_eq!(b, ["version = \"3.1.0\""]);
    assert_eq!(
        versions(path, "Cargo.toml"),
        [
            "a = { path = \"crates/a\", version = \"1.1.0\" }",
            "b = { path = \"crates/b\", version = \"3.1.0\" }"
        ]
    );
}

/// A calver package gets a version for any commit, the root does not.
#[test]
fn dependency_entries_change_without_a_new_root_version() {
    let config = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"crates/a\"\n\
        scheme = \"calver\"\n";
    let files = cargo(&[(".git-std.toml", config)]);
    let repo = repository(&files, "chore: change", &BOTH);
    let path = repo.path();

    bump(path, &[]);

    assert_eq!(git(path, &["tag", "--list", "v*"]), "v3.0.0\n");
    let version = versions(path, "crates/a/Cargo.toml").remove(0);
    assert_ne!(version, "version = \"1.0.0\"");
    assert_eq!(
        versions(path, "Cargo.toml"),
        [
            format!("a = {{ path = \"crates/a\", {version} }}"),
            "b = { path = \"crates/b\", version = \"2.0.0\" }".to_string()
        ]
    );
}

#[test]
fn a_dependency_entry_without_a_version_gives_no_warning() {
    let root = CARGO_ROOT.replace(", version = \"1.0.0\"", "");
    let files = cargo(&[("Cargo.toml", &root)]);
    let repo = repository(&files, "feat: add", &BOTH);

    let printed = bump(repo.path(), &[]);

    assert!(!printed.contains("version not updated"), "{printed}");
    assert_eq!(
        versions(repo.path(), "Cargo.toml"),
        ["b = { path = \"crates/b\", version = \"2.1.0\" }"]
    );
}

#[test]
fn npm_and_deno_packages_get_the_version_of_their_tag() {
    for (manifest, members) in [("package.json", "workspaces"), ("deno.json", "workspace")] {
        let root = format!(
            "{{\n  \"name\": \"root\",\n  \"version\": \"3.0.0\",\n  \
             \"{members}\": [\"./crates/a\", \"./crates/b\"]\n}}\n"
        );
        let package = |name: &str, version: &str| {
            format!("{{\n  \"name\": \"{name}\",\n  \"version\": \"{version}\"\n}}\n")
        };
        let (a, b) = (package("a", "1.0.0"), package("b", "2.0.0"));
        let names = [
            manifest.to_string(),
            format!("crates/a/{manifest}"),
            format!("crates/b/{manifest}"),
        ];
        let files = [(&*names[0], &*root), (&*names[1], &*a), (&*names[2], &*b)];
        let repo = repository(&files, "feat: add", &["crates/a/change"]);

        bump(repo.path(), &[]);

        for (name, version) in names.iter().zip(["3.1.0", "1.1.0", "2.0.0"]) {
            let line = format!("\"version\": \"{version}\"");
            assert_eq!(versions(repo.path(), name), [line], "{name}");
        }
    }
}
