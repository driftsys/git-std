//! `git std bump --push`, with one package and in monorepo mode.

use std::path::{Path, PathBuf};
use std::process::Output;

use serde_json::Value;

/// Make Git ignore the configuration of the user and of the system.
const NO_USER_CONFIG: [(&str, &str); 2] = [
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
];

/// The configuration of each mode, and the tags that a bump creates.
const MODES: [(&str, &str); 2] = [
    ("", "v1.1.0\n"),
    (
        "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"a\"\n",
        "a@1.1.0\nv1.1.0\n",
    ),
];

fn git(path: &Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .args(args)
        .envs(NO_USER_CONFIG)
        .current_dir(path)
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap()
}

struct Fixture {
    _dir: tempfile::TempDir,
    repo: PathBuf,
    remote: PathBuf,
}

/// A repository at version 1.0.0 with one new commit, and a bare repository as
/// the remotes `origin` and `other`. The `post-bump` hook writes the tags of the
/// remote to a file.
fn fixture(config: &str) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let (repo, remote) = (dir.path().join("repo"), dir.path().join("remote.git"));
    std::fs::create_dir_all(repo.join("a")).unwrap();
    std::fs::create_dir(repo.join(".githooks")).unwrap();
    std::fs::create_dir(&remote).unwrap();
    git(&remote, &["init", "--quiet", "--bare"]);
    git(&repo, &["init", "--quiet", "--initial-branch=main"]);
    git(&repo, &["config", "user.name", "Test"]);
    git(&repo, &["config", "user.email", "test@test.com"]);
    git(&repo, &["config", "core.excludesFile", "/dev/null"]);
    for name in ["origin", "other"] {
        git(&repo, &["remote", "add", name, "../remote.git"]);
    }
    std::fs::write(repo.join(".git-std.toml"), config).unwrap();
    std::fs::write(repo.join("a/file"), "old\n").unwrap();
    let hook = "git ls-remote --tags --refs origin > .git/tags-at-post-bump\n";
    std::fs::write(repo.join(".githooks/post-bump.hooks"), hook).unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "--quiet", "-m", "chore: initialize"]);
    git(&repo, &["tag", "v1.0.0"]);
    git(&repo, &["tag", "a@1.0.0"]);
    std::fs::write(repo.join("a/file"), "new\n").unwrap();
    git(&repo, &["commit", "--quiet", "--all", "-m", "feat: add"]);
    Fixture {
        _dir: dir,
        repo,
        remote,
    }
}

fn bump(repo: &Path, args: &[&str]) -> Output {
    assert_cmd::Command::cargo_bin("git-std")
        .unwrap()
        .arg("bump")
        .args(args)
        .envs(NO_USER_CONFIG)
        .env_remove("GIT_STD_SKIP_HOOKS")
        .current_dir(repo)
        .output()
        .unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn push_sends_the_release_commit_and_its_tags_before_post_bump() {
    for (config, tags) in MODES {
        let Fixture { repo, remote, .. } = &fixture(config);

        let output = bump(repo, &["--push"]);

        assert_eq!(output.status.code(), Some(0), "{output:?}");
        let text = stderr(&output);
        assert!(text.contains("Pushed to origin"), "{text}");
        assert!(!text.contains("Push with"), "{text}");
        assert_eq!(git(remote, &["tag"]), tags);
        let head = git(repo, &["rev-parse", "HEAD"]);
        assert_eq!(git(remote, &["rev-parse", "main"]), head);
        let seen = std::fs::read_to_string(repo.join(".git/tags-at-post-bump")).unwrap();
        assert_eq!(seen.lines().count(), tags.lines().count(), "{seen}");
    }
}

#[test]
fn push_works_when_only_the_root_or_only_a_package_gets_a_new_version() {
    let (config, _) = MODES[1];
    // A tag on the last commit leaves no new commit for its owner.
    for (released, tags) in [("v1.0.0", "a@1.1.0\n"), ("a@1.0.0", "v1.1.0\n")] {
        let Fixture { repo, remote, .. } = &fixture(config);
        git(repo, &["tag", "--force", released]);

        let output = bump(repo, &["--push"]);

        assert_eq!(output.status.code(), Some(0), "{output:?}");
        assert_eq!(git(remote, &["tag"]), tags);
        let head = git(repo, &["rev-parse", "HEAD"]);
        assert_eq!(git(remote, &["rev-parse", "main"]), head);
    }
}

#[test]
fn push_updates_the_current_branch() {
    for (config, tags) in MODES {
        let Fixture { repo, remote, .. } = &fixture(config);
        git(repo, &["checkout", "--quiet", "-b", "release"]);

        let output = bump(repo, &["--push", "--yes"]);

        assert_eq!(output.status.code(), Some(0), "{output:?}");
        assert_eq!(git(remote, &["tag"]), tags);
        let branches = git(remote, &["branch", "--format", "%(refname:short)"]);
        assert_eq!(branches, "release\n");
        let head = git(repo, &["rev-parse", "HEAD"]);
        assert_eq!(git(remote, &["rev-parse", "release"]), head);
    }
}

#[test]
fn push_keeps_the_commits_of_a_remote_branch_that_has_moved() {
    for (config, tags) in MODES {
        let Fixture { repo, remote, .. } = &fixture(config);
        let tree = git(remote, &["mktree"]);
        let identity = ["-c", "user.name=Other", "-c", "user.email=other@test.com"];
        let commit = ["commit-tree", tree.trim(), "-m", "feat: other"];
        let other = git(remote, &[&identity[..], &commit].concat());
        git(remote, &["update-ref", "refs/heads/main", other.trim()]);

        let output = bump(repo, &["--push"]);

        assert_eq!(output.status.code(), Some(2), "{output:?}");
        assert!(stderr(&output).contains("cannot push to origin: "));
        assert_eq!(git(remote, &["rev-parse", "main"]), other);
        assert_eq!(git(remote, &["tag"]), "");
        assert_eq!(git(repo, &["tag", "--points-at", "HEAD"]), tags);
    }
}

/// The `update` hook runs for each ref, so it can refuse only one of them.
#[cfg(unix)]
#[test]
fn a_remote_that_refuses_the_branch_or_a_tag_gets_nothing() {
    use std::os::unix::fs::PermissionsExt;

    for (config, tags) in MODES {
        for refused in ["refs/heads/*", "refs/tags/v*"] {
            let Fixture { repo, remote, .. } = &fixture(config);
            let hook = remote.join("hooks/update");
            std::fs::create_dir_all(remote.join("hooks")).unwrap();
            let script = format!("#!/bin/sh\ncase $1 in {refused}) exit 1 ;; esac\n");
            std::fs::write(&hook, script).unwrap();
            std::fs::set_permissions(&hook, PermissionsExt::from_mode(0o755)).unwrap();

            let output = bump(repo, &["--push"]);

            assert_eq!(output.status.code(), Some(2), "{refused}: {output:?}");
            assert!(stderr(&output).contains("cannot push to origin: "));
            assert_eq!(git(remote, &["for-each-ref"]), "", "{refused}");
            assert_eq!(git(repo, &["tag", "--points-at", "HEAD"]), tags);
        }
    }
}

#[test]
fn push_sends_older_annotated_tags_too() {
    let Fixture { repo, remote, .. } = &fixture("");
    git(repo, &["tag", "-a", "-m", "old", "old", "HEAD~1"]);
    git(repo, &["push", "--quiet", "origin", "main"]);

    let output = bump(repo, &["--push"]);

    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(git(remote, &["tag"]), "old\nv1.1.0\n");
}

#[test]
fn a_remote_without_atomic_pushes_gets_nothing() {
    for (config, tags) in MODES {
        let Fixture { repo, remote, .. } = &fixture(config);
        git(remote, &["config", "receive.advertiseAtomic", "false"]);

        let output = bump(repo, &["--push"]);

        assert_eq!(output.status.code(), Some(2), "{output:?}");
        let text = stderr(&output);
        assert!(text.contains("cannot push to origin: "), "{text}");
        assert!(text.contains("--atomic"), "{text}");
        assert_eq!(git(remote, &["for-each-ref"]), "");
        assert_eq!(git(repo, &["tag", "--points-at", "HEAD"]), tags);
    }
}

#[test]
fn json_names_the_remote_of_the_push() {
    for (config, tags) in MODES {
        let Fixture { repo, remote, .. } = &fixture(config);

        for (args, tags) in [(&["--dry-run"][..], ""), (&[], tags)] {
            let output = bump(
                repo,
                &[&["--push", "other", "--format", "json"], args].concat(),
            );

            let result: Value = serde_json::from_slice(&output.stdout).unwrap();
            assert_eq!(result["pushed_to"], "other", "{result}");
            let text = stderr(&output);
            assert!(!text.contains("Pushed to"), "{text}");
            assert_eq!(git(remote, &["tag"]), tags);
        }
    }
}

#[test]
fn a_dry_run_states_the_push() {
    for (config, _) in MODES {
        let Fixture { repo, remote, .. } = &fixture(config);
        let dry_run = |args: &[&str]| {
            let output = bump(repo, &[&["--dry-run"], args].concat());
            assert_eq!(output.status.code(), Some(0), "{output:?}");
            output
        };

        let text = stderr(&dry_run(&["--push"]));
        assert!(text.contains("Would push to origin"), "{text}");
        for option in ["--no-tag", "--no-commit"] {
            let text = stderr(&dry_run(&["--push", option]));
            assert!(text.contains("Would skip push to origin"), "{text}");
            let plan = dry_run(&["--push", option, "--format", "json"]);
            let plan: Value = serde_json::from_slice(&plan.stdout).unwrap();
            assert_eq!(plan.get("pushed_to"), None, "{plan}");
        }
        let text = stderr(&dry_run(&[]));
        assert!(!text.contains("push"), "{text}");

        assert_eq!(git(remote, &["for-each-ref"]), "");
    }
}

#[test]
fn a_bump_without_a_commit_or_tags_does_not_push() {
    let warning = "--push skipped: incompatible with --no-commit or --no-tag";
    for (config, _) in MODES {
        for option in ["--no-tag", "--no-commit"] {
            for format in ["text", "json"] {
                let Fixture { repo, remote, .. } = &fixture(config);

                let output = bump(repo, &["--push", option, "--format", format]);

                assert_eq!(output.status.code(), Some(0), "{output:?}");
                let text = stderr(&output);
                assert!(text.contains(warning), "{text}");
                assert!(!text.contains("Push with"), "{text}");
                if format == "json" {
                    let result: Value = serde_json::from_slice(&output.stdout).unwrap();
                    assert_eq!(result.get("pushed_to"), None, "{result}");
                }
                assert_eq!(git(remote, &["for-each-ref"]), "");
                // The hook runs if there is a release commit.
                let hook_ran = repo.join(".git/tags-at-post-bump").exists();
                assert_eq!(hook_ran, option == "--no-tag");
            }
        }
    }
}

#[test]
fn a_bump_without_push_prints_the_push_command() {
    for (config, _) in MODES {
        let Fixture { repo, remote, .. } = &fixture(config);

        let text = stderr(&bump(repo, &[]));

        assert!(text.contains("Push with: git push --follow-tags"), "{text}");
        assert!(!text.contains("--push skipped"), "{text}");
        assert_eq!(git(remote, &["for-each-ref"]), "");
    }
}

#[test]
fn a_failed_push_is_an_error_and_keeps_the_release() {
    for (config, tags) in MODES {
        for format in ["text", "json"] {
            let Fixture { repo, .. } = &fixture(config);

            let output = bump(repo, &["--push", "missing", "--format", format]);

            assert_eq!(output.status.code(), Some(2), "{output:?}");
            let printed = if format == "json" {
                let error: Value = serde_json::from_slice(&output.stdout).unwrap();
                let error = error.to_string();
                assert!(error.contains("GITSTD-GIT-OPERATION"), "{error}");
                error
            } else {
                stderr(&output)
            };
            // The text after the remote is from Git.
            assert!(printed.contains("cannot push to missing: "), "{printed}");
            assert!(printed.contains("'missing'"), "{printed}");
            assert!(!stderr(&output).contains("Pushed to"), "{output:?}");
            assert_eq!(git(repo, &["tag", "--points-at", "HEAD"]), tags);
            assert!(!repo.join(".git/tags-at-post-bump").exists());
        }
    }
}
