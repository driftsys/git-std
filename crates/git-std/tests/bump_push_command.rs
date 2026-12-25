//! The command that a bump without `--push` prints, and the Git setting that
//! makes `--push` leave out the release.

mod bump_push_support;

use bump_push_support::{Fixture, MODES, bump, fixture, git, stderr};

const PUSH: &str = "git push --atomic --no-follow-tags --recurse-submodules=no origin";

/// The printed command, without the text before it.
fn printed_command(text: &str) -> &str {
    let (_, command) = text.split_once("Push with: ").expect(text);
    command.lines().next().unwrap()
}

/// Run the printed command and return whether it succeeds.
#[cfg(unix)]
fn run(repo: &std::path::Path, command: &str) -> bool {
    std::process::Command::new("sh")
        .args(["-c", command])
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .current_dir(repo)
        .output()
        .unwrap()
        .status
        .success()
}

#[test]
fn the_command_names_the_branch_and_each_release_tag() {
    let expected = [
        format!("{PUSH} refs/heads/main refs/tags/v1.1.0"),
        format!("{PUSH} refs/heads/main refs/tags/v1.1.0 refs/tags/a@1.1.0"),
    ];
    for ((config, _), expected) in MODES.into_iter().zip(expected) {
        let Fixture { repo, remote, .. } = &fixture(config);
        let text = stderr(&bump(repo, &[]));
        assert_eq!(printed_command(&text), expected);
        assert_eq!(git(remote, &["for-each-ref"]), "");
    }
}

#[cfg(unix)]
#[test]
fn the_command_pushes_the_release_or_nothing() {
    for (config, tags) in MODES {
        for remote_has_the_tag in [false, true] {
            let Fixture { repo, remote, .. } = &fixture(config);
            // The setting must not send a push to the submodules.
            git(repo, &["config", "push.recurseSubmodules", "only"]);
            // A local tag with the name of the branch must not matter.
            git(repo, &["tag", "main"]);
            if remote_has_the_tag {
                let other = "HEAD:refs/tags/v1.1.0";
                git(
                    repo,
                    &["push", "-q", "--recurse-submodules=no", "origin", other],
                );
            }
            let text = stderr(&bump(repo, &[]));

            let pushed = run(repo, printed_command(&text));

            assert_eq!(pushed, !remote_has_the_tag, "{text}");
            if pushed {
                assert_eq!(git(remote, &["tag"]), tags);
                let head = git(repo, &["rev-parse", "HEAD"]);
                assert_eq!(git(remote, &["rev-parse", "refs/heads/main"]), head);
            } else {
                assert_eq!(git(remote, &["tag"]), "v1.1.0\n");
                assert_eq!(git(remote, &["branch"]), "");
            }
        }
    }
}

#[cfg(unix)]
#[test]
fn a_branch_with_a_special_character_is_quoted() {
    let Fixture { repo, remote, .. } = &fixture("");
    git(repo, &["checkout", "-q", "-b", "a&b'c"]);
    let text = stderr(&bump(repo, &["--yes"]));
    assert!(run(repo, printed_command(&text)), "{text}");
    assert_eq!(git(remote, &["tag"]), "v1.1.0\n");
}

#[test]
fn without_a_branch_the_command_has_a_placeholder() {
    let Fixture { repo, .. } = &fixture("");
    git(repo, &["checkout", "-q", "--detach"]);
    let text = stderr(&bump(repo, &["--yes"]));
    assert_eq!(
        printed_command(&text),
        format!("{PUSH} HEAD:refs/heads/<branch> refs/tags/v1.1.0")
    );
}

#[test]
fn without_a_release_tag_there_is_no_command() {
    for (config, _) in MODES {
        for option in ["--no-tag", "--no-commit"] {
            let Fixture { repo, .. } = &fixture(config);
            let output = bump(repo, &[option]);
            assert_eq!(output.status.code(), Some(0), "{output:?}");
            assert!(!stderr(&output).contains("Push with"), "{output:?}");
        }
    }
}

#[test]
fn push_stops_if_git_pushes_only_submodules() {
    for (config, _) in MODES {
        for arguments in [
            &["--push"][..],
            &["--push", "--dry-run"],
            &["--push", "--format", "json"],
            &["--push", "--stable", "--first-major-release"],
        ] {
            if arguments.contains(&"--stable") && !config.is_empty() {
                continue;
            }
            let Fixture { repo, remote, .. } = &fixture(config);
            git(repo, &["config", "push.recurseSubmodules", "only"]);
            let state = ["for-each-ref"];
            let before = git(repo, &state);

            let output = bump(repo, arguments);

            assert_eq!(output.status.code(), Some(2), "{arguments:?}: {output:?}");
            let text = format!(
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                stderr(&output)
            );
            let message = "cannot push to origin: push.recurseSubmodules=only";
            assert!(text.contains(message), "{arguments:?}: {text}");
            assert_eq!(git(repo, &state), before, "{arguments:?}");
            assert_eq!(git(repo, &["status", "--porcelain"]), "", "{arguments:?}");
            assert_eq!(git(remote, &["for-each-ref"]), "", "{arguments:?}");
        }
    }
}

#[test]
fn the_setting_does_not_matter_without_a_push() {
    let Fixture { repo, .. } = &fixture("");
    git(repo, &["config", "push.recurseSubmodules", "only"]);
    for arguments in [&["--dry-run"][..], &["--push", "--no-tag"], &[]] {
        let output = bump(repo, arguments);
        assert_eq!(output.status.code(), Some(0), "{arguments:?}: {output:?}");
    }
}
