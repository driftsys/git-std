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

/// Create a workspace with the root at version 3.0.0, the packages `a` at 1.0.0
/// and `b` at 2.0.0, the given configuration and hooks, and one new commit in
/// both packages.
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
    for (name, version) in [("a", "1.0.0"), ("b", "2.0.0")] {
        std::fs::create_dir_all(path.join(format!("crates/{name}/src"))).unwrap();
        write(
            &format!("crates/{name}/Cargo.toml"),
            &format!("[package]\nname = \"{name}\"\nversion = \"{version}\"\nedition = \"2021\"\n"),
        );
        write(&format!("crates/{name}/src/lib.rs"), "");
    }
    std::fs::create_dir(path.join(".githooks")).unwrap();
    for (hook, commands) in hooks {
        write(&format!(".githooks/{hook}.hooks"), commands);
    }
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", "chore: initialize"]);
    for tag in ["v3.0.0", "a@1.0.0", "b@2.0.0"] {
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

/// A hook that logs its name, its arguments, whether the manifest of `a` still
/// has the old version, whether the changelogs exist, and the number of tags.
fn log_state(hook: &str) -> String {
    format!(
        "echo \"{hook} args=$# version=$1 old=$(grep -c 1.0.0 crates/a/Cargo.toml) \
         changelogs=$(ls CHANGELOG.md crates/a/CHANGELOG.md 2>/dev/null | wc -l | tr -d ' ') \
         tags=$(git tag | wc -l | tr -d ' ')\" >> .git/hooks.log\n\
         echo printed-by-{hook}\n"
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
            "pre-bump args=0 version= old=1 changelogs=0 tags=3\n\
             post-version args=1 version=3.1.0 old=0 changelogs=0 tags=3\n\
             post-changelog args=0 version= old=0 changelogs=2 tags=3\n\
             post-bump args=0 version= old=0 changelogs=2 tags=6\n",
            "{format}"
        );
        if format == "json" {
            let result: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
            assert_eq!(result["status"], "applied");
            let stderr = String::from_utf8_lossy(&output.stderr);
            for hook in HOOKS {
                assert!(stderr.contains(&format!("printed-by-{hook}")), "{stderr}");
            }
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
    assert_eq!(git(repo.path(), &["tag", "--list", "v*"]), "v3.0.0\n");
    assert_ne!(git(repo.path(), &["tag", "--list", "a@*"]), "a@1.0.0\n");
    assert_eq!(read(repo.path(), ".git/hooks.log"), "args=0\n");
}

/// Run a bump in which `hook` fails, in both formats, check how the failure is
/// reported, and pass the repository to `check`.
fn failing_hook(hook: &str, check: impl Fn(&Path)) {
    let commands = HOOKS.map(|name| {
        let end = if name == hook { "false\n" } else { "" };
        format!("echo {name} >> .git/hooks.log\n{end}")
    });
    let hooks: Vec<(&str, &str)> = HOOKS
        .into_iter()
        .zip(commands.iter().map(String::as_str))
        .collect();
    let position = HOOKS.iter().position(|name| *name == hook).unwrap();
    for (format, code) in [("text", 1), ("json", 2)] {
        let repo = workspace("", &hooks, "feat: add");

        let output = bump(repo.path(), &["--format", format]);

        assert_eq!(output.status.code(), Some(code), "{hook}: {output:?}");
        if format == "json" {
            let _: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(stdout.contains("GITSTD-LIFECYCLE-HOOK"), "{stdout}");
            assert!(
                stdout.contains(&format!("{hook} lifecycle hook failed")),
                "{stdout}"
            );
        }
        let ran = HOOKS[..=position].join("\n") + "\n";
        assert_eq!(read(repo.path(), ".git/hooks.log"), ran, "no later hook");
        check(repo.path());
    }
}

/// The subject of the last commit and all tags.
fn release_state(repo: &Path) -> String {
    git(repo, &["log", "-1", "--format=%s"]) + &git(repo, &["tag", "--list"])
}

const NOT_RELEASED: &str = "feat: add\na@1.0.0\nb@2.0.0\nv3.0.0\n";

#[test]
fn a_failing_pre_bump_hook_stops_the_bump_before_any_change() {
    failing_hook("pre-bump", |repo| {
        assert_eq!(git(repo, &["status", "--porcelain"]), "");
        assert_eq!(release_state(repo), NOT_RELEASED);
    });
}

#[test]
fn a_failing_post_version_hook_stops_the_bump_before_the_changelogs() {
    failing_hook("post-version", |repo| {
        assert!(!read(repo, "crates/a/Cargo.toml").contains("1.0.0"));
        for changelog in ["CHANGELOG.md", "crates/a/CHANGELOG.md"] {
            assert!(!repo.join(changelog).exists(), "{changelog}");
        }
        assert_eq!(release_state(repo), NOT_RELEASED);
    });
}

#[test]
fn a_failing_post_changelog_hook_stops_the_bump_before_the_commit() {
    failing_hook("post-changelog", |repo| {
        assert!(repo.join("CHANGELOG.md").exists());
        assert_eq!(release_state(repo), NOT_RELEASED);
    });
}

#[test]
fn a_failing_post_bump_hook_fails_the_bump_after_the_tags() {
    failing_hook("post-bump", |repo| {
        let tags = git(repo, &["tag", "--list", "*.1.0"]);
        assert_eq!(tags, "a@1.1.0\nb@2.1.0\nv3.1.0\n");
    });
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
    assert_eq!(git(repo.path(), &["show", "v3.1.0:built.txt"]), "3.1.0\n");
}

#[test]
fn options_skip_the_same_hooks_as_in_a_single_package_bump() {
    let commands = HOOKS.map(|hook| format!("echo {hook} >> .git/hooks.log\n"));
    let hooks: Vec<(&str, &str)> = HOOKS
        .into_iter()
        .zip(commands.iter().map(String::as_str))
        .collect();
    let all = "pre-bump\npost-version\npost-changelog\npost-bump\n";
    let cases: [(&[&str], &str); 6] = [
        (&["--dry-run"], ""),
        (&["--dry-run", "--format", "json"], ""),
        (&["--skip-changelog"], "pre-bump\npost-version\npost-bump\n"),
        (&["--no-commit"], "pre-bump\npost-version\npost-changelog\n"),
        (&["--no-tag"], all),
        (&["--package", "a"], all),
    ];
    for (options, expected) in cases {
        let repo = workspace("", &hooks, "feat: add");

        let output = bump(repo.path(), options);

        assert_eq!(output.status.code(), Some(0), "{options:?}: {output:?}");
        assert_eq!(read(repo.path(), ".git/hooks.log"), expected, "{options:?}");
    }
}

#[test]
fn hooks_run_when_only_the_root_gets_a_new_version() {
    let repo = workspace(
        "",
        &[("post-version", "echo \"$1\" > .git/hooks.log\n")],
        "chore: change",
    );
    git(
        repo.path(),
        &["commit", "--quiet", "--allow-empty", "-m", "feat: root"],
    );

    let output = bump(repo.path(), &[]);

    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(git(repo.path(), &["tag", "--list", "a@*"]), "a@1.0.0\n");
    assert_eq!(read(repo.path(), ".git/hooks.log"), "3.1.0\n");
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
