//! Lifecycle hooks of `git std bump` in monorepo mode.

use std::path::Path;

use assert_cmd::Command;

/// Make Git ignore the configuration of the user and of the system.
const NO_USER_CONFIG: [(&str, &str); 2] = [
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
];

/// A version file that only the root version changes.
const ROOT_FILE: &str = "[[version_files]]\npath = \"root.txt\"\nregex = 'root (\\S+)'\n";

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
/// both packages. `root.txt` holds the root version.
fn workspace(config: &str, hooks: &[(&str, &str)], commit: &str) -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    let path = repo.path();
    git(path, &["init", "--quiet", "--initial-branch=main"]);
    git(path, &["config", "user.name", "Test"]);
    git(path, &["config", "user.email", "test@test.com"]);
    let write = |name: &str, content: &str| std::fs::write(path.join(name), content).unwrap();
    write(
        ".git-std.toml",
        &format!("monorepo = true\n{config}{ROOT_FILE}"),
    );
    write("root.txt", "root 3.0.0\n");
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

/// A hook that logs its name, its arguments, the content of `root.txt`, the
/// changelogs that exist, and the number of tags.
fn log_state(hook: &str) -> String {
    format!(
        "echo \"{hook} args=$# version=$1 $(cat root.txt) \
         changelogs=$(ls CHANGELOG.md crates/a/CHANGELOG.md 2>/dev/null | tr '\\n' ',') \
         tags=$(git tag | wc -l | tr -d ' ')\" >> .git/hooks.log\n"
    )
}

/// Pair each hook with its commands, as `workspace` expects them.
fn all_hooks(commands: &[String; 4]) -> Vec<(&str, &str)> {
    HOOKS
        .into_iter()
        .zip(commands.iter().map(String::as_str))
        .collect()
}

#[test]
fn each_hook_runs_once_at_its_point_of_the_bump() {
    // The second command prints a text that is not part of the command itself.
    let commands = HOOKS.map(|hook| log_state(hook) + "echo \"$((40+2)) from " + hook + "\"\n");
    let hooks = all_hooks(&commands);
    for format in ["text", "json"] {
        let repo = workspace("", &hooks, "feat: add");

        let output = bump(repo.path(), &["--format", format]);

        assert_eq!(output.status.code(), Some(0), "{output:?}");
        let both = "CHANGELOG.md,crates/a/CHANGELOG.md,";
        assert_eq!(
            read(repo.path(), ".git/hooks.log"),
            format!(
                "pre-bump args=0 version= root 3.0.0 changelogs= tags=3\n\
                 post-version args=1 version=3.1.0 root 3.1.0 changelogs= tags=3\n\
                 post-changelog args=0 version= root 3.1.0 changelogs={both} tags=3\n\
                 post-bump args=0 version= root 3.1.0 changelogs={both} tags=6\n"
            ),
            "{format}"
        );
        if format == "json" {
            let result: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
            assert_eq!(result["status"], "applied");
            let stderr = String::from_utf8_lossy(&output.stderr);
            for hook in HOOKS {
                assert!(stderr.contains(&format!("42 from {hook}")), "{stderr}");
            }
        }
    }
}

#[test]
fn post_version_runs_after_the_manifests_of_all_packages_are_written() {
    let command = "grep -c -e '\"1.0.0\"' -e '\"2.0.0\"' crates/a/Cargo.toml crates/b/Cargo.toml";
    let hook = format!("{command} > .git/hooks.log; true\n");
    let repo = workspace("", &[("post-version", &hook)], "feat: add");

    let output = bump(repo.path(), &[]);

    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(
        read(repo.path(), ".git/hooks.log"),
        "crates/a/Cargo.toml:0\ncrates/b/Cargo.toml:0\n"
    );
}

#[test]
fn changes_of_a_post_changelog_hook_to_the_changelogs_are_released() {
    let changelogs = ["CHANGELOG.md", "crates/a/CHANGELOG.md"];
    let hook = changelogs.map(|file| format!("echo formatted >> {file}\n"));
    let repo = workspace("", &[("post-changelog", &hook.concat())], "feat: add");

    let output = bump(repo.path(), &[]);

    assert_eq!(output.status.code(), Some(0), "{output:?}");
    for file in changelogs {
        let released = git(repo.path(), &["show", &format!("v3.1.0:{file}")]);
        assert!(released.ends_with("formatted\n"), "{file}: {released}");
    }
}

/// A calver package gets a version for any commit, the root does not.
#[test]
fn all_hooks_run_when_only_a_package_gets_a_new_version() {
    let config = "[[packages]]\nname = \"a\"\npath = \"crates/a\"\nscheme = \"calver\"\n";
    let commands = HOOKS.map(log_state);
    let repo = workspace(config, &all_hooks(&commands), "chore: change");

    let output = bump(repo.path(), &[]);

    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(git(repo.path(), &["tag", "--list", "v*"]), "v3.0.0\n");
    assert_eq!(
        read(repo.path(), ".git/hooks.log"),
        "pre-bump args=0 version= root 3.0.0 changelogs= tags=3\n\
         post-version args=0 version= root 3.0.0 changelogs= tags=3\n\
         post-changelog args=0 version= root 3.0.0 changelogs=crates/a/CHANGELOG.md, tags=3\n\
         post-bump args=0 version= root 3.0.0 changelogs=crates/a/CHANGELOG.md, tags=4\n"
    );
}

/// Run a bump in which `hook` fails, in both formats, check how the failure is
/// reported, and pass the repository to `check`.
fn failing_hook(hook: &str, check: impl Fn(&Path)) {
    let commands = HOOKS.map(|name| {
        // The reason is printed as a text that is not part of the command.
        let end = if name == hook {
            "echo \"reason $((40+2))\"; exit 7\n"
        } else {
            ""
        };
        format!("echo {name} >> .git/hooks.log\n{end}")
    });
    let hooks = all_hooks(&commands);
    let position = HOOKS.iter().position(|name| *name == hook).unwrap();
    for (format, code) in [("text", 1), ("json", 2)] {
        let repo = workspace("", &hooks, "feat: add");

        let output = bump(repo.path(), &["--format", format]);

        assert_eq!(output.status.code(), Some(code), "{hook}: {output:?}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("hook command failed"), "{stderr}");
        assert!(stderr.contains("(exit 7)"), "{stderr}");
        if format == "json" {
            assert!(stderr.contains("reason 42"), "{stderr}");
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
    let commands = HOOKS.map(|hook| format!("echo {hook} $1 >> .git/hooks.log\n"));
    let hooks = all_hooks(&commands);
    let all = "pre-bump\npost-version 3.1.0\npost-changelog\npost-bump\n";
    let no_changelog = "pre-bump\npost-version 3.1.0\npost-bump\n";
    let no_commit = "pre-bump\npost-version 3.1.0\npost-changelog\n";
    let cases: [(&[&str], &str); 6] = [
        (&["--dry-run"], ""),
        (&["--dry-run", "--format", "json"], ""),
        (&["--skip-changelog"], no_changelog),
        (&["--no-commit"], no_commit),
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
fn all_hooks_run_when_only_the_root_gets_a_new_version() {
    let commands = HOOKS.map(log_state);
    let repo = workspace("", &all_hooks(&commands), "chore: change");
    git(
        repo.path(),
        &["commit", "--quiet", "--allow-empty", "-m", "feat: root"],
    );

    let output = bump(repo.path(), &[]);

    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(git(repo.path(), &["tag", "--list", "a@*"]), "a@1.0.0\n");
    assert_eq!(
        read(repo.path(), ".git/hooks.log"),
        "pre-bump args=0 version= root 3.0.0 changelogs= tags=3\n\
         post-version args=1 version=3.1.0 root 3.1.0 changelogs= tags=3\n\
         post-changelog args=0 version= root 3.1.0 changelogs=CHANGELOG.md, tags=3\n\
         post-bump args=0 version= root 3.1.0 changelogs=CHANGELOG.md, tags=4\n"
    );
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
