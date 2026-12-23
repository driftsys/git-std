//! Lifecycle hooks of `git std bump` in monorepo mode.

use std::path::Path;

use assert_cmd::Command;

/// Make Git ignore the configuration of the user and of the system.
const NO_USER_CONFIG: [(&str, &str); 2] = [
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
];

const HOOKS: [&str; 4] = ["pre-bump", "post-version", "post-changelog", "post-bump"];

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

/// Create a workspace with the packages `a` and `b` at version 1.0.0, the given
/// configuration and hooks, and one new commit in both packages.
fn workspace(config: &str, hooks: &[(&str, &str)], commit: &str) -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    let path = repo.path();
    git(path, &["init", "--quiet", "--initial-branch=main"]);
    git(path, &["config", "user.name", "Test"]);
    git(path, &["config", "user.email", "test@test.com"]);
    let write = |name: &str, content: &str| std::fs::write(path.join(name), content).unwrap();
    write(".git-std.toml", &format!("monorepo = true\n{config}"));
    write(
        "Cargo.toml",
        "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"2\"\n",
    );
    for name in ["a", "b"] {
        std::fs::create_dir_all(path.join(format!("crates/{name}/src"))).unwrap();
        write(
            &format!("crates/{name}/Cargo.toml"),
            &format!("[package]\nname = \"{name}\"\nversion = \"1.0.0\"\nedition = \"2021\"\n"),
        );
        write(&format!("crates/{name}/src/lib.rs"), "");
    }
    std::fs::create_dir(path.join(".githooks")).unwrap();
    for (hook, commands) in hooks {
        write(&format!(".githooks/{hook}.hooks"), commands);
    }
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", "chore: initialize"]);
    for tag in ["v1.0.0", "a@1.0.0", "b@1.0.0"] {
        git(path, &["tag", tag]);
    }
    for name in ["a", "b"] {
        write(&format!("crates/{name}/src/lib.rs"), "// new\n");
    }
    git(path, &["commit", "--quiet", "--all", "-m", commit]);
    repo
}

fn bump(repo: &Path, args: &[&str]) -> std::process::Output {
    Command::cargo_bin("git-std")
        .unwrap()
        .arg("bump")
        .args(args)
        .envs(NO_USER_CONFIG)
        .env_remove("GIT_STD_SKIP_HOOKS")
        .current_dir(repo)
        .output()
        .unwrap()
}

/// Read a file that a hook wrote, or return an empty text if it is absent.
fn read(repo: &Path, name: &str) -> String {
    std::fs::read_to_string(repo.join(name)).unwrap_or_default()
}

/// A hook that logs its name, its arguments, the version in the manifest of
/// `a`, whether the changelogs exist, and the number of tags.
fn log_state(hook: &str) -> String {
    format!(
        "echo \"{hook} args=$# version=$1 $(grep ^version crates/a/Cargo.toml) \
         changelogs=$(ls CHANGELOG.md crates/a/CHANGELOG.md 2>/dev/null | wc -l | tr -d ' ') \
         tags=$(git tag | wc -l | tr -d ' ')\" >> .git/hooks.log\n"
    )
}

#[test]
fn each_hook_runs_once_at_its_point_of_the_bump() {
    let commands = HOOKS.map(log_state);
    let hooks: Vec<(&str, &str)> = HOOKS
        .into_iter()
        .zip(commands.iter().map(String::as_str))
        .collect();
    for format in ["text", "json"] {
        let repo = workspace("", &hooks, "feat: add");

        let output = bump(repo.path(), &["--format", format]);

        assert_eq!(output.status.code(), Some(0), "{output:?}");
        assert_eq!(
            read(repo.path(), ".git/hooks.log"),
            "pre-bump args=0 version= version = \"1.0.0\" changelogs=0 tags=3\n\
             post-version args=1 version=1.1.0 version = \"1.1.0\" changelogs=0 tags=3\n\
             post-changelog args=0 version= version = \"1.1.0\" changelogs=2 tags=3\n\
             post-bump args=0 version= version = \"1.1.0\" changelogs=2 tags=6\n",
            "{format}"
        );
        if format == "json" {
            let result: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
            assert_eq!(result["status"], "applied");
        }
    }
}

/// A calver package gets a version for any commit, the root does not.
#[test]
fn post_version_gets_no_argument_without_a_root_version() {
    let config = "[[packages]]\nname = \"a\"\npath = \"crates/a\"\nscheme = \"calver\"\n";
    let repo = workspace(
        config,
        &[("post-version", "echo \"args=$#\" > .git/hooks.log\n")],
        "chore: change",
    );

    let output = bump(repo.path(), &[]);

    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(git(repo.path(), &["tag", "--list", "v*"]), "v1.0.0\n");
    assert_ne!(git(repo.path(), &["tag", "--list", "a@*"]), "a@1.0.0\n");
    assert_eq!(read(repo.path(), ".git/hooks.log"), "args=0\n");
}

#[test]
fn a_failing_pre_bump_hook_stops_the_bump_before_any_change() {
    for (format, code) in [("text", 1), ("json", 2)] {
        let repo = workspace("", &[("pre-bump", "! false\n")], "feat: add");
        let head = git(repo.path(), &["rev-parse", "HEAD"]);

        let output = bump(repo.path(), &["--format", format]);

        assert_eq!(output.status.code(), Some(code), "{output:?}");
        if format == "json" {
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(stdout.contains("GITSTD-LIFECYCLE-HOOK"), "{stdout}");
        }
        assert_eq!(git(repo.path(), &["status", "--porcelain"]), "");
        assert_eq!(git(repo.path(), &["rev-parse", "HEAD"]), head);
        assert_eq!(
            git(repo.path(), &["tag", "--list"]),
            "a@1.0.0\nb@1.0.0\nv1.0.0\n"
        );
    }
}

#[test]
fn a_failing_hook_after_the_writes_stops_the_bump_before_the_commit() {
    for hook in ["post-version", "post-changelog"] {
        let repo = workspace("", &[(hook, "false\n")], "feat: add");
        let head = git(repo.path(), &["rev-parse", "HEAD"]);

        let output = bump(repo.path(), &[]);

        assert_eq!(output.status.code(), Some(1), "{hook}: {output:?}");
        assert_eq!(git(repo.path(), &["rev-parse", "HEAD"]), head, "{hook}");
        assert_eq!(git(repo.path(), &["tag", "--list", "*1.1.0"]), "", "{hook}");
    }
}

#[test]
fn a_failing_post_bump_hook_fails_the_bump_after_the_tags() {
    let repo = workspace("", &[("post-bump", "false\n")], "feat: add");

    let output = bump(repo.path(), &[]);

    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert_eq!(
        git(repo.path(), &["tag", "--list", "*1.1.0"]),
        "a@1.1.0\nb@1.1.0\nv1.1.0\n"
    );
}

#[test]
fn a_file_that_a_hook_stages_is_released() {
    let repo = workspace(
        "",
        &[(
            "post-version",
            "echo \"$1\" > built.txt\ngit add built.txt\n",
        )],
        "feat: add",
    );

    let output = bump(repo.path(), &[]);

    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(git(repo.path(), &["show", "v1.1.0:built.txt"]), "1.1.0\n");
}

#[test]
fn options_skip_the_same_hooks_as_in_a_single_package_bump() {
    let commands = HOOKS.map(|hook| format!("echo {hook} >> .git/hooks.log\n"));
    let hooks: Vec<(&str, &str)> = HOOKS
        .into_iter()
        .zip(commands.iter().map(String::as_str))
        .collect();
    for (option, expected) in [
        ("--dry-run", ""),
        ("--skip-changelog", "pre-bump\npost-version\npost-bump\n"),
        ("--no-commit", "pre-bump\npost-version\npost-changelog\n"),
        (
            "--no-tag",
            "pre-bump\npost-version\npost-changelog\npost-bump\n",
        ),
    ] {
        let repo = workspace("", &hooks, "feat: add");

        let output = bump(repo.path(), &[option]);

        assert_eq!(output.status.code(), Some(0), "{option}: {output:?}");
        assert_eq!(read(repo.path(), ".git/hooks.log"), expected, "{option}");
    }
}

#[test]
fn no_hook_runs_when_there_is_nothing_to_bump() {
    let repo = workspace(
        "",
        &[("pre-bump", "echo ran > .git/hooks.log\n")],
        "chore: change",
    );

    let output = bump(repo.path(), &[]);

    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(read(repo.path(), ".git/hooks.log"), "");
}
