//! An npm workspace with links between its packages, and with packages below
//! `node_modules`: the search for an entry such as `packages/**` ends, and nothing below
//! `node_modules` is a package or a commit scope.
//!
//! The tests need symbolic links, so they do not run on Windows.
#![cfg(unix)]

mod version_file_support;

use std::os::unix::fs::symlink;
use std::path::Path;
use std::time::{Duration, Instant};

use version_file_support::{NO_USER_CONFIG, git, repository, repository_without_tag_of_a};

const MONOREPO: (&str, &str) = (".git-std.toml", "monorepo = true\n");
/// The command ends in less than 1 s. A search that follows the links does not end.
const LIMIT: Duration = Duration::from_secs(30);

/// Run `git std`. If the command does not end within [`LIMIT`], stop this process and
/// fail.
fn ends(repo: &Path, args: &[&str]) -> std::process::Output {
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

/// The exit code of `git std lint --strict` for a commit with `scope`.
fn strict_lint(repo: &Path, scope: &str) -> Option<i32> {
    let message = format!("fix({scope}): x");
    let output = ends(repo, &["lint", "--strict", &message]);
    assert!(matches!(output.status.code(), Some(0 | 1)), "{output:?}");
    output.status.code()
}

fn manifest(name: &str) -> String {
    format!("{{\"name\": \"{name}\", \"version\": \"1.0.0\"}}")
}

/// The names of the packages that a bump would release.
fn planned(repo: &Path) -> Vec<String> {
    let output = ends(repo, &["bump", "--dry-run", "--format", "json"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let plan: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let packages = plan["packages"].as_array().unwrap().iter();
    let mut names: Vec<_> = packages
        .map(|package| {
            let name = package["name"].as_str().unwrap();
            format!("{name} {}", package["path"].as_str().unwrap())
        })
        .collect();
    names.sort();
    names
}

/// The workspace of the issue, as yarn 4 installs it with `nodeLinker: pnpm`: `core`
/// depends on `lint` and `test`, and both depend on `core`.
fn linked_workspace(workspaces: &str) -> tempfile::TempDir {
    let repo = repository(&[
        MONOREPO,
        ("package.json", &format!("{{\"workspaces\": {workspaces}}}")),
        (".gitignore", "node_modules\n"),
        ("packages/core/package.json", &manifest("core")),
        ("packages/lint/package.json", &manifest("lint")),
        ("packages/test/package.json", &manifest("test")),
    ]);
    for (package, dependency) in [
        ("core", "lint"),
        ("core", "test"),
        ("lint", "core"),
        ("test", "core"),
    ] {
        let modules = repo
            .path()
            .join("packages")
            .join(package)
            .join("node_modules");
        std::fs::create_dir_all(&modules).unwrap();
        symlink(format!("../../{dependency}"), modules.join(dependency)).unwrap();
    }
    repo
}

const PACKAGES: [&str; 3] = [
    "core packages/core",
    "lint packages/lint",
    "test packages/test",
];

#[test]
fn the_bump_ends_with_links_between_packages_in_node_modules() {
    let repo = linked_workspace(r#"{"packages": ["packages/**"]}"#);

    assert_eq!(planned(repo.path()), PACKAGES);
}

#[test]
fn the_bump_ends_for_a_plain_list_too() {
    let repo = linked_workspace(r#"["packages/**"]"#);

    assert_eq!(planned(repo.path()), PACKAGES);
}

/// The commit hook runs this command.
#[test]
fn the_strict_lint_ends_with_links_between_packages_in_node_modules() {
    let repo = linked_workspace(r#"{"packages": ["packages/**"]}"#);

    assert_eq!(strict_lint(repo.path(), "core"), Some(0));
}

/// A link is not searched, and it is no second package with the name of its target.
#[test]
fn a_link_to_a_directory_is_not_searched_and_is_no_package() {
    let repo = repository_without_tag_of_a(&[
        MONOREPO,
        ("package.json", r#"{"workspaces": ["packages/**"]}"#),
        ("packages/a/package.json", &manifest("a")),
        ("packages/b/package.json", &manifest("b")),
    ]);
    let packages = repo.path().join("packages");
    symlink("../b", packages.join("a/peer")).unwrap();
    symlink("../a", packages.join("b/peer")).unwrap();

    assert_eq!(planned(repo.path()), ["a packages/a", "b packages/b"]);
}

/// `dep` in `packages/b/node_modules` is no package and no commit scope with `entries`.
fn assert_no_scope_below_node_modules(entries: &str) {
    let repo = repository(&[
        MONOREPO,
        ("package.json", &format!("{{\"workspaces\": {entries}}}")),
        ("packages/b/package.json", &manifest("b")),
        ("packages/b/node_modules/dep/package.json", &manifest("dep")),
    ]);

    assert_eq!(strict_lint(repo.path(), "b"), Some(0));
    assert_eq!(strict_lint(repo.path(), "dep"), Some(1));
    let output = ends(repo.path(), &["--context"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let context = String::from_utf8(output.stdout).unwrap();
    assert!(context.contains("b\n"), "{context}");
    assert!(!context.contains("dep"), "{context}");
    assert_eq!(planned(repo.path()), ["b packages/b"]);
}

#[test]
fn a_package_that_a_wildcard_finds_below_node_modules_is_no_commit_scope() {
    assert_no_scope_below_node_modules(r#"["packages/**"]"#);
}

#[test]
fn a_package_that_an_entry_names_below_node_modules_is_no_commit_scope() {
    assert_no_scope_below_node_modules(r#"["packages/b", "packages/b/node_modules/dep"]"#);
}

/// Before, the bump stopped for this member, because its manifest is behind a link.
#[test]
fn a_link_that_a_wildcard_matches_is_no_member_and_no_commit_scope() {
    let repo = repository_without_tag_of_a(&[
        MONOREPO,
        ("package.json", r#"{"workspaces": ["packages/*"]}"#),
        ("packages/a/package.json", &manifest("a")),
        ("shared/l/package.json", &manifest("@org/l")),
    ]);
    symlink("../shared/l", repo.path().join("packages/l")).unwrap();

    assert_eq!(planned(repo.path()), ["a packages/a"]);
    assert_eq!(strict_lint(repo.path(), "a"), Some(0));
    assert_eq!(strict_lint(repo.path(), "@org/l"), Some(1));
}

/// Before, the bump stopped, because the list gave no package.
#[test]
fn a_list_that_matches_only_below_node_modules_does_not_decide_the_packages() {
    for entries in [
        r#"["packages/b/node_modules/*"]"#,
        r#"["packages/b/node_modules/dep"]"#,
    ] {
        let repo = repository(&[
            MONOREPO,
            ("package.json", &format!("{{\"workspaces\": {entries}}}")),
            ("packages/b/node_modules/dep/package.json", &manifest("dep")),
            ("libs/h/VERSION", "1.0.0\n"),
        ]);

        assert_eq!(planned(repo.path()), ["h libs/h"], "{entries}");
    }
}

/// An older version of git-std released a package below `node_modules`.
#[test]
fn the_tag_command_refuses_a_release_commit_with_a_package_below_node_modules() {
    let repo = repository(&[
        MONOREPO,
        ("package.json", r#"{"workspaces": ["packages/**"]}"#),
        ("packages/b/package.json", &manifest("b")),
        ("packages/b/node_modules/dep/package.json", &manifest("dep")),
    ]);
    let subject = "chore(release): b@1.0.0, dep@1.0.0";
    git(
        repo.path(),
        &["commit", "--quiet", "--allow-empty", "-m", subject],
    );

    let output = ends(repo.path(), &["tag", "HEAD"]);

    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(error.contains("unknown release package: dep"), "{error}");
    assert_eq!(git(repo.path(), &["tag", "--points-at", "HEAD"]), "");
}
