//! `git std bump --push`, with one package and in monorepo mode.

mod bump_push_support;

use bump_push_support::{Fixture, MODES, bump, fixture, git, stderr};
use serde_json::Value;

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
        let mut patterns = vec!["refs/heads/*", "refs/tags/v*"];
        if tags.contains("a@") {
            patterns.push("refs/tags/a@*");
        }
        for refused in patterns {
            let Fixture { repo, remote, .. } = &fixture(config);
            let hook = remote.join("hooks/update");
            std::fs::create_dir_all(remote.join("hooks")).unwrap();
            let script = format!("#!/bin/sh\ncase $1 in {refused}) exit 1 ;; esac\n");
            std::fs::write(&hook, script).unwrap();
            std::fs::set_permissions(&hook, PermissionsExt::from_mode(0o755)).unwrap();

            let output = bump(repo, &["--push"]);

            assert_eq!(output.status.code(), Some(2), "{refused}: {output:?}");
            let text = stderr(&output);
            assert!(text.contains("cannot push to origin: "), "{text}");
            assert_eq!(git(remote, &["for-each-ref"]), "", "{refused}");
            assert_eq!(git(repo, &["tag", "--points-at", "HEAD"]), tags);
        }
    }
}

/// The remote already has the commit of `old`, but not the tag. The tag `other`
/// is not in the history of the branch, so it is not sent.
#[test]
fn push_sends_older_annotated_tags_too() {
    let Fixture { repo, remote, .. } = &fixture("");
    git(repo, &["tag", "-a", "-m", "old", "old", "HEAD~1"]);
    let tree = git(repo, &["rev-parse", "HEAD^{tree}"]);
    let other = git(repo, &["commit-tree", tree.trim(), "-m", "feat: other"]);
    git(repo, &["tag", "-a", "-m", "other", "other", other.trim()]);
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
            let has_command = stderr(&output).contains("to push the release: git push ");
            assert_eq!(has_command, format == "text", "{output:?}");
            assert_eq!(git(repo, &["tag", "--points-at", "HEAD"]), tags);
            assert!(!repo.join(".git/tags-at-post-bump").exists());
        }
    }
}

/// A `git push --no-verify` without refs would push the commit without its tag.
#[cfg(unix)]
#[test]
fn a_failed_pre_push_hook_prints_the_command_that_pushes_the_tags() {
    use std::os::unix::fs::PermissionsExt;

    for ((config, tags), remote) in MODES.into_iter().zip(["origin", "other"]) {
        let Fixture { repo, .. } = &fixture(config);
        let hook = repo.join(".git/hooks/pre-push");
        std::fs::create_dir_all(repo.join(".git/hooks")).unwrap();
        std::fs::write(&hook, "#!/bin/sh\nexit 1\n").unwrap();
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();

        let output = bump(repo, &["--push", remote]);

        assert_eq!(output.status.code(), Some(2), "{output:?}");
        let text = stderr(&output);
        let options = "--atomic --no-follow-tags --recurse-submodules=check";
        let start = format!("git push {options} {remote} refs/heads/main:refs/heads/main ");
        let (_, refs) = text
            .split_once(&start)
            .unwrap_or_else(|| panic!("no push command: {text}"));
        let refs = refs.lines().next().unwrap().split(' ');
        let mut pushed: Vec<_> = refs
            .map(|refspec| refspec.split(':').next().unwrap().replace("refs/tags/", ""))
            .collect();
        pushed.sort();
        assert_eq!(pushed, tags.lines().collect::<Vec<_>>(), "{text}");
    }
}

/// Git then runs the push in the submodule too, which has no release tag.
#[test]
fn a_submodule_is_pushed_on_demand() {
    let Fixture { _dir, repo, remote } = &fixture("");
    let sub_remote = _dir.path().join("sub.git");
    let local = ["-c", "protocol.file.allow=always"];
    git(repo, &["push", "--quiet", "origin", "main"]);
    let source = ["clone", "--quiet", "--bare", "../remote.git", "../sub.git"];
    git(repo, &[&local[..], &source].concat());
    git(&sub_remote, &["symbolic-ref", "HEAD", "refs/heads/main"]);
    let add = ["submodule", "--quiet", "add", "../sub.git", "sub"];
    git(repo, &[&local[..], &add].concat());
    let sub = repo.join("sub");
    git(&sub, &["config", "user.name", "Test"]);
    git(&sub, &["config", "user.email", "test@test.com"]);
    git(
        &sub,
        &["commit", "--quiet", "--allow-empty", "-m", "feat: sub"],
    );
    git(repo, &["add", "."]);
    git(repo, &["commit", "--quiet", "-m", "feat: add sub"]);
    git(repo, &["config", "push.recurseSubmodules", "on-demand"]);

    let output = bump(repo, &["--push"]);

    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(git(remote, &["tag"]), "v1.1.0\n");
    let head = git(&sub, &["rev-parse", "HEAD"]);
    assert_eq!(git(&sub_remote, &["rev-parse", "main"]), head);
}
