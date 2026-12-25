//! Commands give the same result in a subdirectory as in the root of the work
//! tree, also in a linked worktree.

use std::path::Path;

use assert_cmd::Command;

/// No settings of the user, and fixed dates, so that commit ids are equal.
const GIT_ENVIRONMENT: [(&str, &str); 4] = [
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
    ("GIT_AUTHOR_DATE", "2026-01-01T12:00:00Z"),
    ("GIT_COMMITTER_DATE", "2026-01-01T12:00:00Z"),
];

const CONFIG: &str = "types = [\"feat\", \"custom\"]\nscopes = \"auto\"\nstrict = true\n\n\
    [versioning]\ntag_prefix = \"rel-\"\n\n\
    [changelog]\ntitle = \"Our changes\"\n\n\
    [changelog.sections]\nfeat = \"New things\"\n";

fn git(dir: &Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .args(args)
        .envs(GIT_ENVIRONMENT)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap()
}

/// A repository with `config`, the tag `rel-1.0.0` and one commit after it,
/// which changes the package `api`.
fn repository(config: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init", "-q", "-b", "main"]);
    git(root, &["config", "user.name", "Test"]);
    git(root, &["config", "user.email", "test@example.com"]);
    std::fs::create_dir_all(root.join("crates/api")).unwrap();
    std::fs::create_dir_all(root.join("sub")).unwrap();
    std::fs::write(root.join("sub/file"), "").unwrap();
    std::fs::write(root.join(".git-std.toml"), config).unwrap();
    let manifest = |name: &str| {
        format!("[package]\nname = \"{name}\"\nversion = \"1.0.0\"\nedition = \"2021\"\n")
    };
    std::fs::write(root.join("Cargo.toml"), manifest("root")).unwrap();
    std::fs::write(root.join("crates/api/Cargo.toml"), manifest("api")).unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "-q", "-m", "feat(api): start"]);
    git(root, &["tag", "rel-1.0.0"]);
    git(root, &["tag", "api@1.0.0"]);
    std::fs::write(root.join("crates/api/new"), "").unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "-q", "-m", "feat(api): add a thing"]);
    dir
}

/// Exit code, stdout and stderr of `git-std`.
fn git_std(dir: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let output = Command::cargo_bin("git-std")
        .unwrap()
        .args(args)
        .envs(GIT_ENVIRONMENT)
        .env("CARGO_NET_OFFLINE", "true")
        .env("GIT_STD_NO_UPDATE_CHECK", "1")
        .current_dir(dir)
        .output()
        .unwrap();
    (
        output.status.code(),
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

/// Check that `args` gives the same output in a subdirectory, and in a
/// subdirectory of a linked worktree. The output must contain `expected`.
fn assert_same_output(config: &str, args: &[&str], expected: &str) {
    let repo = repository(config);
    let root = repo.path();
    let parent = tempfile::tempdir().unwrap();
    let linked = parent.path().join("linked");
    git(root, &["worktree", "add", "-q", linked.to_str().unwrap()]);

    let at_root = git_std(root, args);

    let printed = format!("{}{}", at_root.1, at_root.2);
    assert!(printed.contains(expected), "{args:?}: {at_root:?}");
    assert_eq!(git_std(&root.join("sub"), args), at_root, "{args:?}");
    assert_eq!(git_std(&linked.join("sub"), args), at_root, "{args:?}");
}

#[test]
fn bump_plans_the_same_version() {
    assert_same_output(CONFIG, &["bump", "--dry-run"], "rel-1.1.0");
}

#[test]
fn monorepo_bump_plans_the_same_versions() {
    let config = "monorepo = true\n[versioning]\ntag_prefix = \"rel-\"\n\
        [[packages]]\nname = \"api\"\npath = \"crates/api\"\n";
    assert_same_output(config, &["bump", "--dry-run"], "api@1.1.0");
    assert_same_output(config, &["changelog", "--package", "api"], "add a thing");
    assert_same_output(config, &["changelog", "--full"], "add a thing");
}

#[test]
fn a_package_path_can_start_with_a_dot() {
    for path in ["./crates/api", "crates/../crates/api", "."] {
        for scheme in ["semver", "calver"] {
            let config = format!(
                "monorepo = true\n[[packages]]\nname = \"api\"\npath = \"{path}\"\n\
                 scheme = \"{scheme}\"\n"
            );
            assert_same_output(&config, &["bump", "--dry-run"], "tag: api@");
            assert_same_output(&config, &["changelog", "--package", "api"], "add a thing");
        }
    }
}

#[test]
fn a_commit_outside_a_package_does_not_change_it() {
    for scheme in ["semver", "calver"] {
        let config = format!(
            "monorepo = true\n[[packages]]\nname = \"api\"\npath = \"./crates/api\"\n\
             scheme = \"{scheme}\"\n"
        );
        let repo = repository(&config);
        let sub = repo.path().join("sub");
        git(repo.path(), &["tag", "api@2026.1.0"]);
        std::fs::write(sub.join("other"), "").unwrap();
        git(repo.path(), &["add", "."]);
        git(repo.path(), &["commit", "-q", "-m", "feat: outside"]);

        let bump = git_std(&sub, &["bump", "--dry-run"]);
        let changelog = git_std(&sub, &["changelog", "--package", "api"]);

        assert_eq!(bump.0, Some(0), "{bump:?}");
        assert!(!bump.2.contains("tag: api@"), "{scheme}: {bump:?}");
        assert!(
            changelog.2.contains("no unreleased changes"),
            "{changelog:?}"
        );
    }
}

#[test]
fn a_linked_worktree_uses_its_own_configuration() {
    let repo = repository(CONFIG);
    let parent = tempfile::tempdir().unwrap();
    let linked = parent.path().join("linked");
    let path = linked.to_str().unwrap();
    git(repo.path(), &["worktree", "add", "-q", path]);
    let config = CONFIG.replace("rel-", "other-");
    std::fs::write(linked.join(".git-std.toml"), config).unwrap();

    let output = git_std(&linked.join("sub"), &["bump", "--dry-run"]);

    assert!(output.2.contains("Would tag:    other-"), "{output:?}");
}

#[test]
fn lint_uses_the_types_and_scopes_of_the_project() {
    assert_same_output(CONFIG, &["lint", "custom(api): change"], "valid");
    assert_same_output(CONFIG, &["lint", "fix(api): change"], "fix");
    assert_same_output(CONFIG, &["lint", "feat(other): change"], "other");
}

#[test]
fn changelog_uses_the_project_configuration() {
    assert_same_output(CONFIG, &["changelog"], "New things");
    assert_same_output(CONFIG, &["changelog", "--full"], "Our changes");
}

#[test]
fn version_uses_the_tag_prefix_of_the_project() {
    assert_same_output(CONFIG, &["version"], "1.0.0");
    assert_same_output(CONFIG, &["version", "--next"], "1.1.0");
}

#[test]
fn registry_lists_the_types_of_the_project() {
    assert_same_output(CONFIG, &["registry", "--format", "json"], "custom");
}

/// The commits, branches and tags, and what is not committed.
fn release(root: &Path) -> String {
    let log = git(root, &["log", "--all", "--format=%D %H %s", "-p"]);
    let status = git(root, &["status", "--porcelain"]);
    format!("{log}{status}")
}

#[test]
fn bump_writes_the_same_release() {
    let monorepo = "monorepo = true\n[versioning]\ntag_prefix = \"rel-\"\n\
        [[packages]]\nname = \"api\"\npath = \"crates/api\"\n";
    let cases: [(&str, &[&str], &str); 3] = [
        (CONFIG, &["bump"], "refs/tags/rel-1.1.0"),
        (CONFIG, &["bump", "--stable"], "refs/heads/stable-v1.0"),
        (monorepo, &["bump"], "refs/tags/api@1.1.0"),
    ];
    for (config, args, new_ref) in cases {
        let at_root = repository(config);
        let in_sub = repository(config);

        assert_eq!(git_std(at_root.path(), args).0, Some(0), "{args:?}");
        let output = git_std(&in_sub.path().join("sub"), args);

        assert_eq!(output.0, Some(0), "{args:?}: {output:?}");
        assert_eq!(release(in_sub.path()), release(at_root.path()), "{args:?}");
        git(in_sub.path(), &["rev-parse", "--verify", new_ref]);
    }
}

/// Paths on the command line stay relative to the current directory, except
/// `--write` with `changelog --package`.
#[test]
fn path_arguments_are_relative_to_the_current_directory() {
    let repo = repository(CONFIG);
    let sub = repo.path().join("sub");
    std::fs::write(sub.join("NOTES.md"), "# Changelog\n\nEarlier text\n").unwrap();
    std::fs::write(sub.join("message"), "custom(api): change\n").unwrap();

    let lint = git_std(&sub, &["lint", "--file", "message"]);
    let changelog = git_std(&sub, &["changelog", "--write", "NOTES.md"]);

    assert_eq!(lint.0, Some(0), "{lint:?}");
    assert_eq!(changelog.0, Some(0), "{changelog:?}");
    let notes = std::fs::read_to_string(sub.join("NOTES.md")).unwrap();
    assert!(notes.contains("add a thing"), "{notes}");
    assert!(notes.contains("Earlier text"), "{notes}");
    assert!(!repo.path().join("NOTES.md").exists());
}

#[test]
fn a_package_changelog_is_written_in_the_package() {
    let config = "monorepo = true\n[[packages]]\nname = \"api\"\npath = \"crates/api\"\n";
    let repo = repository(config);
    let notes = repo.path().join("crates/api/NOTES.md");
    std::fs::write(&notes, "# Changelog\n\nEarlier text\n").unwrap();
    let args = ["changelog", "--package", "api", "--write", "NOTES.md"];

    let output = git_std(&repo.path().join("sub"), &args);

    assert_eq!(output.0, Some(0), "{output:?}");
    let written = git(repo.path(), &["status", "--porcelain"]);
    assert_eq!(written, "?? crates/api/NOTES.md\n");
    let notes = std::fs::read_to_string(notes).unwrap();
    assert!(notes.contains("add a thing"), "{notes}");
    assert!(notes.contains("Earlier text"), "{notes}");
}

#[test]
fn changelog_without_a_path_is_written_in_the_root() {
    for args in [
        &["changelog", "--write"][..],
        &["changelog", "--write", "--full"],
        &["changelog", "--write", "--range", "rel-1.0.0..HEAD"],
    ] {
        let dir = repository(CONFIG);
        let root = dir.path();
        let old = "# Our changes\n\n## 0.1.0 (2025-01-01)\n\n- earlier\n";
        std::fs::write(root.join("CHANGELOG.md"), old).unwrap();
        let (code, _, stderr) = git_std(&root.join("sub"), args);
        assert_eq!(code, Some(0), "{args:?}: {stderr}");
        assert!(stderr.contains("wrote CHANGELOG.md"), "{args:?}: {stderr}");
        let written = std::fs::read_to_string(root.join("CHANGELOG.md")).unwrap();
        assert!(written.contains("add a thing"), "{args:?}: {written}");
        let keeps_old = written.contains("## 0.1.0 (2025-01-01)\n\n- earlier\n");
        assert_eq!(keeps_old, !args.contains(&"--full"), "{args:?}: {written}");
        assert!(!root.join("sub/CHANGELOG.md").exists(), "{args:?}");
    }
}

#[test]
fn full_changelog_of_a_monorepo_is_written_in_the_root() {
    for (path, written) in [(None, "CHANGELOG.md"), (Some("NOTES.md"), "sub/NOTES.md")] {
        let dir = repository(&format!("monorepo = true\n{CONFIG}"));
        let root = dir.path();
        let args = ["changelog", "--full", "--write"].into_iter().chain(path);
        let (code, _, stderr) = git_std(&root.join("sub"), &args.collect::<Vec<_>>());
        assert_eq!(code, Some(0), "{path:?}: {stderr}");
        let mut files: Vec<_> = git(root, &["status", "--porcelain", "-uall"])
            .lines()
            .map(|line| line[3..].to_string())
            .collect();
        files.sort();
        let mut expected = vec!["crates/api/CHANGELOG.md", written];
        expected.sort();
        assert_eq!(files, expected, "{path:?}");
    }
}
