//! The destination of each ref in the printed push command, and the hint after a
//! failed push.

mod bump_push_support;

use std::path::Path;

use bump_push_support::{Fixture, MODES, bump, fixture, git, stderr};

const RETRY: &str = "to push the release: ";

/// Run the printed command and return whether it succeeds.
#[cfg(unix)]
fn run(repo: &Path, text: &str) -> bool {
    let (_, command) = text.split_once("Push with: ").expect(text);
    std::process::Command::new("sh")
        .args(["-c", command.lines().next().unwrap()])
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .current_dir(repo)
        .output()
        .unwrap()
        .status
        .success()
}

/// Add a commit to `main` of the remote that the repository does not have.
fn move_remote(remote: &Path) {
    let tree = "refs/heads/main^{tree}";
    let user = ["-c", "user.name=Other", "-c", "user.email=other@test.com"];
    let commit = ["commit-tree", tree, "-p", "refs/heads/main", "-m", "other"];
    let oid = git(remote, &[&user[..], &commit].concat());
    git(remote, &["update-ref", "refs/heads/main", oid.trim()]);
}

/// Give the remote the branch `main`, before the release.
fn publish(repo: &Path) {
    let main = "refs/heads/main:refs/heads/main";
    git(repo, &["push", "-q", "origin", main]);
}

#[cfg(unix)]
#[test]
fn a_configured_forced_refspec_does_not_force_the_printed_command() {
    for (config, _) in MODES {
        let Fixture { repo, remote, .. } = &fixture(config);
        publish(repo);
        move_remote(remote);
        let refspec = "+refs/heads/*:refs/heads/*";
        git(repo, &["config", "remote.origin.push", refspec]);
        let before = git(remote, &["for-each-ref"]);
        let text = stderr(&bump(repo, &[]));

        assert!(!run(repo, &text), "{text}");
        assert_eq!(git(remote, &["for-each-ref"]), before);
    }
}

#[cfg(unix)]
#[test]
fn push_default_upstream_does_not_rename_the_branch() {
    for (config, tags) in MODES {
        let Fixture { repo, remote, .. } = &fixture(config);
        publish(repo);
        git(repo, &["push", "-q", "origin", "HEAD:refs/heads/shared"]);
        git(repo, &["config", "push.default", "upstream"]);
        git(repo, &["config", "branch.main.remote", "origin"]);
        git(repo, &["config", "branch.main.merge", "refs/heads/shared"]);
        let shared = git(remote, &["rev-parse", "refs/heads/shared"]);
        let text = stderr(&bump(repo, &[]));

        assert!(run(repo, &text), "{text}");
        let head = git(repo, &["rev-parse", "HEAD"]);
        assert_eq!(git(remote, &["rev-parse", "refs/heads/main"]), head);
        assert_eq!(git(remote, &["rev-parse", "refs/heads/shared"]), shared);
        assert_eq!(git(remote, &["tag"]), tags);
    }
}

#[cfg(unix)]
fn pre_push_hook(repo: &Path, script: &str) {
    use std::os::unix::fs::PermissionsExt;
    let hook = repo.join(".git/hooks/pre-push");
    std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
    std::fs::write(&hook, format!("#!/bin/sh\n{script}")).unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[cfg(unix)]
#[test]
fn a_pre_push_hook_that_changes_the_branch_does_not_change_the_hint() {
    let Fixture { repo, .. } = &fixture("");
    pre_push_hook(repo, "git checkout -q -b later\nexit 1\n");

    let text = stderr(&bump(repo, &["--push"]));

    assert_eq!(git(repo, &["branch", "--show-current"]).trim(), "later");
    let branch = " refs/heads/main:refs/heads/main refs/tags/v1.1.0:";
    assert!(text.contains(RETRY) && text.contains(branch), "{text}");
}

/// Git does not push over the commits, and the release tag would stay on the old
/// commit after a rebase.
#[test]
fn a_remote_branch_with_other_commits_gets_no_command() {
    for (config, _) in MODES {
        for is_fetched in [false, true] {
            let Fixture { repo, remote, .. } = &fixture(config);
            publish(repo);
            move_remote(remote);
            if is_fetched {
                git(repo, &["fetch", "-q", "origin"]);
            }

            let output = bump(repo, &["--push"]);

            assert_eq!(output.status.code(), Some(2), "{output:?}");
            let text = stderr(&output);
            assert!(!text.contains(RETRY), "{is_fetched}: {text}");
            assert!(text.contains("has other commits"), "{text}");
        }
    }
}

#[test]
fn the_push_url_is_the_one_that_is_compared() {
    let Fixture { repo, remote, .. } = &fixture("");
    publish(repo);
    move_remote(remote);
    // Only the push URL has the other commit.
    let empty = repo.with_file_name("empty.git");
    git(repo, &["init", "-q", "--bare", "../empty.git"]);
    let url = empty.to_str().unwrap();
    git(repo, &["config", "remote.origin.url", url]);
    let push_url = ["config", "remote.origin.pushurl", "../remote.git"];
    git(repo, &push_url);

    let text = stderr(&bump(repo, &["--push"]));

    assert!(text.contains("has other commits"), "{text}");
    assert!(!text.contains(RETRY), "{text}");
}

/// The remote branch is behind, so the same push can succeed later.
#[cfg(unix)]
#[test]
fn a_push_that_fails_for_another_reason_keeps_the_command() {
    let Fixture { repo, .. } = &fixture("");
    publish(repo);
    pre_push_hook(repo, "exit 1\n");

    let text = stderr(&bump(repo, &["--push"]));

    assert!(text.contains(RETRY), "{text}");
    assert!(!text.contains("has other commits"), "{text}");
}

#[cfg(unix)]
#[test]
fn a_failed_stable_push_still_names_the_stable_branch() {
    let Fixture { repo, .. } = &fixture("");
    pre_push_hook(repo, "exit 1\n");

    let output = bump(
        repo,
        &["--stable", "--first-major-release", "--push", "--yes"],
    );

    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let text = stderr(&output);
    let stable = " origin refs/heads/stable-v1.0:refs/heads/stable-v1.0";
    let line = text.lines().find(|line| line.contains("Push stable: "));
    assert!(line.is_some_and(|line| line.ends_with(stable)), "{text}");
}
