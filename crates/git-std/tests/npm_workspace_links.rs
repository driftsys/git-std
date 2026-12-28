//! An npm workspace with links between its packages, and with packages below
//! `node_modules`: the search for an entry such as `packages/**` ends, and nothing below
//! `node_modules` is a package or a commit scope. A link to a directory that an entry with a
//! wildcard finds is no member, but the list still decides the packages.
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

/// The commit hook runs this check with `strict = true`.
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

/// Its name is a commit scope, as before; it is no member.
#[test]
fn a_link_that_a_wildcard_matches_is_no_member_but_a_commit_scope() {
    let repo = repository_without_tag_of_a(&[
        MONOREPO,
        ("package.json", r#"{"workspaces": ["packages/*"]}"#),
        ("packages/a/package.json", &manifest("a")),
        ("shared/l/package.json", &manifest("@org/l")),
    ]);
    symlink("../shared/l", repo.path().join("packages/l")).unwrap();

    assert_eq!(planned(repo.path()), ["a packages/a"]);
    assert_eq!(strict_lint(repo.path(), "a"), Some(0));
    assert_eq!(strict_lint(repo.path(), "@org/l"), Some(0));
}

/// The bump with `args` stops, because the list gives no package. It does not release the
/// directories with version files.
fn assert_list_gives_no_package(repo: &Path, args: &[&str]) {
    let output = ends(repo, args);
    assert_eq!(output.status.code(), Some(2), "{args:?}: {output:?}");
    let printed = [&output.stdout[..], &output.stderr[..]].concat();
    let printed = String::from_utf8(printed).unwrap();
    let message = "no packages found: the workspace list in package.json gives no package";
    assert!(printed.contains(message), "{args:?}: {printed}");
    assert!(!printed.contains("legacy"), "{args:?}: {printed}");
    assert!(
        !git(repo, &["tag", "--list"]).contains("legacy@"),
        "{args:?}"
    );
}

const DRY_RUN: [&str; 4] = ["bump", "--dry-run", "--format", "json"];

/// The result does not depend on the directories that `npm install` creates.
#[test]
fn a_list_with_an_entry_below_node_modules_stops_the_bump() {
    let dep = "packages/b/node_modules/dep/package.json";
    for (entries, installed) in [
        (r#"["packages/b/node_modules/*"]"#, Some(dep)),
        (r#"["packages/b/node_modules/dep"]"#, Some(dep)),
        (r#"["packages/b/node_modules/*"]"#, None),
    ] {
        let root = format!("{{\"workspaces\": {entries}}}");
        let mut files = vec![
            MONOREPO,
            ("package.json", &*root),
            ("packages/legacy/VERSION", "1.0.0\n"),
        ];
        let installed_manifest = manifest("dep");
        files.extend(installed.map(|file| (file, &*installed_manifest)));
        let repo = repository(&files);

        assert_list_gives_no_package(repo.path(), &DRY_RUN);
    }
}

/// A repository with the workspace `entries`, a package `packages/legacy` that only the
/// search for version files finds, and a package `ext/web` that no entry names.
fn workspace_beside_legacy(entries: &str) -> tempfile::TempDir {
    let repo = repository(&[
        MONOREPO,
        ("package.json", &format!("{{\"workspaces\": {entries}}}")),
        ("ext/web/package.json", &manifest("web")),
        ("apps/x/keep", ""),
        ("packages/legacy/VERSION", "1.0.0\n"),
    ]);
    std::fs::write(repo.path().join("packages/legacy/change"), "new").unwrap();
    git(repo.path(), &["add", "."]);
    git(
        repo.path(),
        &["commit", "--quiet", "-m", "fix: change legacy"],
    );
    repo
}

#[test]
fn a_list_that_matches_only_links_stops_the_bump() {
    let repo = workspace_beside_legacy(r#"["apps/*"]"#);
    symlink("../ext/web", repo.path().join("apps/web")).unwrap();
    // The bump with `--stable` needs a clean work tree.
    git(repo.path(), &["add", "."]);
    git(
        repo.path(),
        &["commit", "--quiet", "-m", "chore: add a link"],
    );

    assert_list_gives_no_package(repo.path(), &DRY_RUN);
    assert_list_gives_no_package(repo.path(), &["bump", "--stable"]);
    assert_eq!(strict_lint(repo.path(), "web"), Some(0));
}

/// The operating system looks the name `pkg` up. The link that it finds is no member.
#[test]
fn a_list_that_finds_only_a_link_by_a_fixed_name_stops_the_bump() {
    let repo = workspace_beside_legacy(r#"["apps/*/pkg"]"#);
    symlink("../../ext/web", repo.path().join("apps/x/pkg")).unwrap();

    assert_list_gives_no_package(repo.path(), &DRY_RUN);
    assert_eq!(strict_lint(repo.path(), "web"), Some(0));
}

/// The search stops at the link `apps/x/current`, before the last name of the entry. The
/// list still decides: the package `packages/legacy`, which no entry names, is not released.
#[test]
fn a_list_that_stops_at_a_link_before_its_last_name_stops_the_bump() {
    for entries in [r#"["apps/*/current/*"]"#, r#"["apps/*/current/web"]"#] {
        let repo = workspace_beside_legacy(entries);
        symlink("../../ext", repo.path().join("apps/x/current")).unwrap();

        assert_list_gives_no_package(repo.path(), &DRY_RUN);
        assert_eq!(strict_lint(repo.path(), "web"), Some(1), "{entries}");
    }
}

fn assert_link_before_globstar_stops_bump(entries: &str) {
    for target in ["../../ext/web", "../../ext"] {
        let repo = workspace_beside_legacy(entries);
        symlink(target, repo.path().join("apps/x/current")).unwrap();

        assert_list_gives_no_package(repo.path(), &DRY_RUN);
    }
}

#[test]
fn a_fixed_name_before_a_trailing_globstar_stops_the_bump_at_a_link() {
    assert_link_before_globstar_stops_bump(r#"["apps/*/current/**"]"#);
}

#[test]
fn a_wildcard_before_a_trailing_globstar_stops_the_bump_at_a_link() {
    assert_link_before_globstar_stops_bump(r#"["apps/*/*/**"]"#);
}

#[test]
fn a_list_with_a_link_before_a_trailing_globstar_gives_the_real_member() {
    for pattern in ["apps/*/current/**", "apps/*/*/**"] {
        let repo = workspace_beside_legacy(&format!(r#"["{pattern}", "packages/a"]"#));
        let root = repo.path();
        std::fs::create_dir(root.join("packages/a")).unwrap();
        std::fs::write(root.join("packages/a/package.json"), manifest("a")).unwrap();
        git(root, &["add", "packages/a"]);
        git(root, &["commit", "--quiet", "-m", "fix: add a"]);
        symlink("../../ext", root.join("apps/x/current")).unwrap();

        assert_eq!(planned(root), ["a packages/a"], "{pattern}");
    }
}

/// The directory behind the link is no member and no commit scope.
#[test]
fn a_list_that_stops_at_a_link_and_has_a_member_gives_the_member() {
    let entries = r#"["apps/*/current/*", "packages/*"]"#;
    let repo = repository_without_tag_of_a(&[
        MONOREPO,
        ("package.json", &format!("{{\"workspaces\": {entries}}}")),
        ("packages/a/package.json", &manifest("a")),
        ("ext/web/package.json", &manifest("web")),
        ("apps/x/keep", ""),
    ]);
    symlink("../../ext", repo.path().join("apps/x/current")).unwrap();

    assert_eq!(planned(repo.path()), ["a packages/a"]);
    assert_eq!(strict_lint(repo.path(), "web"), Some(1));
}

/// The stop is only for a list that matches a package or names `node_modules`.
#[test]
fn a_list_that_matches_no_manifest_does_not_decide_the_packages() {
    let repo = workspace_beside_legacy(r#"["apps/*"]"#);

    assert_eq!(planned(repo.path()), ["legacy packages/legacy"]);
}

/// A link is not searched if a name without a wildcard names it after a wildcard.
#[test]
fn a_link_that_a_fixed_name_finds_is_not_searched() {
    let entries = r#"["packages/*/peer", "packages/*/peer/*", "packages/*"]"#;
    let repo = repository_without_tag_of_a(&[
        MONOREPO,
        ("package.json", &format!("{{\"workspaces\": {entries}}}")),
        ("packages/a/package.json", &manifest("a")),
        ("shared/l/package.json", &manifest("@org/l")),
        ("shared/l/inner/package.json", &manifest("inner")),
    ]);
    symlink("../../shared/l", repo.path().join("packages/a/peer")).unwrap();

    assert_eq!(planned(repo.path()), ["a packages/a"]);
    assert_eq!(strict_lint(repo.path(), "@org/l"), Some(0));
    assert_eq!(strict_lint(repo.path(), "inner"), Some(1));
}

/// The start of the search, and an entry without a wildcard, can be a link.
#[test]
fn a_link_that_no_wildcard_matches_is_followed() {
    let entries = r#"["link/*", "mods/l", "packages/*"]"#;
    let repo = repository_without_tag_of_a(&[
        MONOREPO,
        ("package.json", &format!("{{\"workspaces\": {entries}}}")),
        ("packages/a/package.json", &manifest("a")),
        ("real/s/package.json", &manifest("below-start")),
        ("shared/l/package.json", &manifest("named")),
        ("mods/keep", ""),
    ]);
    symlink("real", repo.path().join("link")).unwrap();
    symlink("../shared/l", repo.path().join("mods/l")).unwrap();

    assert_eq!(strict_lint(repo.path(), "below-start"), Some(0));
    assert_eq!(strict_lint(repo.path(), "named"), Some(0));
    assert_eq!(strict_lint(repo.path(), "other"), Some(1));
    // The link `mods/l` is a member: when Git tracks it, the bump stops, because it does
    // not write through a link.
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "--quiet", "-m", "feat: add links"]);
    let output = ends(repo.path(), &DRY_RUN);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let printed = String::from_utf8(output.stdout).unwrap();
    let message = "cannot update mods/l/package.json: symbolic link";
    assert!(printed.contains(message), "{printed}");
}

/// macOS finds a directory by a name in another Unicode form.
#[cfg(target_os = "macos")]
#[test]
fn a_fixed_name_in_another_unicode_form_finds_the_directory() {
    let repo = repository_without_tag_of_a(&[
        MONOREPO,
        ("package.json", "{\"workspaces\": [\"apps/*/caf\u{e9}/*\"]}"),
        ("apps/x/cafe\u{301}/y/package.json", &manifest("p")),
    ]);
    // Not every volume finds the name in the other form.
    if repo.path().join("apps/x/caf\u{e9}").is_dir() {
        let names = planned(repo.path());
        assert_eq!(names.len(), 1, "{names:?}");
        assert!(names[0].starts_with("p apps/x/"), "{names:?}");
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
