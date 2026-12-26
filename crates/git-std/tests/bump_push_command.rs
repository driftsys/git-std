//! The command that a bump without `--push` prints, and the Git setting with which
//! `--push` stops, because `git push` would leave out the release.

mod bump_push_support;

use bump_push_support::{Fixture, MODES, bump, fixture, git, stderr};

const PUSH: &str = "git push --atomic --no-follow-tags --recurse-submodules=check origin";

const MAIN: &str = "refs/heads/main:refs/heads/main";

/// The refspec that pushes `name` to the ref of the same name.
fn to_itself(name: &str) -> String {
    format!("{name}:{name}")
}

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
        format!("{PUSH} {MAIN} {}", to_itself("refs/tags/v1.1.0")),
        format!(
            "{PUSH} {MAIN} {} {}",
            to_itself("refs/tags/v1.1.0"),
            to_itself("refs/tags/a@1.1.0")
        ),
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
        format!(
            "{PUSH} HEAD:refs/heads/<branch> {}",
            to_itself("refs/tags/v1.1.0")
        )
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

/// `git push` without a remote uses the same one.
#[test]
fn the_command_uses_the_remote_of_the_branch() {
    let command = |settings: &[&[&str]]| {
        let Fixture { repo, .. } = &fixture("");
        for setting in settings {
            git(repo, setting);
        }
        let text = stderr(&bump(repo, &["--yes"]));
        let command = printed_command(&text).to_string();
        let (_, target) = command.split_once("=check ").expect(&command);
        target.split(' ').next().unwrap().to_string()
    };
    let upstream: &[&str] = &["remote", "add", "upstream", "https://example.com/r.git"];
    let rename: &[&str] = &["remote", "rename", "origin", "company"];
    // The hook of the fixture needs `origin`.
    let remove_hook: &[&str] = &["rm", "-q", ".githooks/post-bump.hooks"];
    let commit: &[&str] = &["commit", "-q", "-m", "chore: remove the hook"];
    let remove: &[&str] = &["remote", "remove", "other"];
    let branch: &[&str] = &["config", "branch.main.remote", "upstream"];
    let push: &[&str] = &["config", "remote.pushDefault", "origin"];
    let local: &[&str] = &["config", "branch.main.remote", "."];
    let detach: &[&str] = &["checkout", "-q", "--detach"];
    let push_upstream: &[&str] = &["config", "remote.pushDefault", "upstream"];
    assert_eq!(command(&[remove_hook, commit, remove, rename]), "company");
    assert_eq!(command(&[upstream]), "origin");
    assert_eq!(command(&[upstream, branch]), "upstream");
    assert_eq!(command(&[upstream, branch, push]), "origin");
    assert_eq!(command(&[upstream, local]), "origin");
    assert_eq!(command(&[upstream, push_upstream, detach]), "upstream");
}

#[test]
fn stable_prints_a_command_for_each_branch() {
    let release = format!("{PUSH} {MAIN} {}", to_itself("refs/tags/v2.0.0"));
    let stable = format!("{PUSH} {}", to_itself("refs/heads/stable-v1.0"));
    for (options, has_release_command) in [
        (&["--dry-run"][..], true),
        (&["--dry-run", "--no-tag"], false),
        (&["--dry-run", "--push"], false),
        (&[], true),
    ] {
        let Fixture { repo, .. } = &fixture("");
        let output = bump(
            repo,
            &[&["--stable", "--first-major-release"], options].concat(),
        );
        let text = stderr(&output);
        assert_eq!(output.status.code(), Some(0), "{options:?}: {text}");
        let has_command = |command: &str| text.lines().any(|line| line.ends_with(command));
        assert!(has_command(&stable), "{options:?}: {text}");
        assert_eq!(
            has_command(&release),
            has_release_command,
            "{options:?}: {text}"
        );
        assert_eq!(
            text.contains("Would push to origin"),
            options.contains(&"--push"),
            "{text}"
        );
    }
}

#[test]
fn the_stable_branch_goes_to_the_remote_of_the_release() {
    for dry_run in [&["--dry-run"][..], &[]] {
        let Fixture { repo, .. } = &fixture("");
        let options = ["--stable", "--first-major-release", "--push", "other"];
        let output = bump(repo, &[&options, dry_run].concat());
        let text = stderr(&output);
        assert_eq!(output.status.code(), Some(0), "{text}");
        let command = format!(
            "{} {}",
            PUSH.replace("origin", "other"),
            to_itself("refs/heads/stable-v1.0")
        );
        assert!(text.lines().any(|line| line.ends_with(&command)), "{text}");
    }
}

#[test]
fn a_hook_that_changes_the_branch_does_not_change_the_command() {
    for (config, _) in MODES {
        let Fixture { repo, .. } = &fixture(config);
        let hook = "! git checkout -q -b later\n";
        std::fs::write(repo.join(".githooks/post-bump.hooks"), hook).unwrap();
        git(repo, &["add", "."]);
        git(repo, &["commit", "-q", "-m", "chore: change the hook"]);
        let text = stderr(&bump(repo, &[]));
        assert_eq!(git(repo, &["branch", "--show-current"]).trim(), "later");
        let expected = format!("{PUSH} {MAIN} {}", to_itself("refs/tags/v1.1.0"));
        assert!(printed_command(&text).starts_with(&expected), "{text}");
    }
}

/// The release would go to the stable branch.
#[test]
fn stable_needs_a_branch() {
    let Fixture { repo, .. } = &fixture("");
    git(repo, &["checkout", "-q", "--detach"]);
    let before = git(repo, &["for-each-ref"]);
    let output = bump(repo, &["--yes", "--stable", "--first-major-release"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(stderr(&output).contains("without a branch"), "{output:?}");
    assert_eq!(git(repo, &["for-each-ref"]), before);
}

#[test]
fn a_bump_without_a_release_does_not_check_the_setting() {
    for (config, _) in MODES {
        let Fixture { repo, .. } = &fixture(config);
        bump(repo, &[]);
        git(repo, &["config", "push.recurseSubmodules", "only"]);
        let output = bump(repo, &["--push"]);
        assert_eq!(output.status.code(), Some(0), "{output:?}");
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
            &["--push", "--stable", "--first-major-release", "--dry-run"],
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

/// A configuration with the packages `a` and `b`, and other names for the tags.
#[cfg(unix)]
const NAMES: &str = "monorepo = true\n[versioning]\ntag_prefix = \"r;$&-\"\n\
    tag_template = \"{name}-v{version}\"\n[[packages]]\nname = \"a\"\npath = \"a\"\n\
    [[packages]]\nname = \"b\"\npath = \"b\"\n";

#[cfg(unix)]
#[test]
fn the_command_pushes_all_tags_under_their_configured_names() {
    let single = "[versioning]\ntag_prefix = \"r;$&-\"\n";
    for (config, tags) in [
        (single, "r;$&-1.1.0\n"),
        (NAMES, "a-v1.1.0\nb-v1.1.0\nr;$&-1.1.0\n"),
    ] {
        let Fixture { repo, remote, .. } = &fixture(config);
        for tag in ["r;$&-1.0.0", "a-v1.0.0", "b-v1.0.0"] {
            git(repo, &["tag", tag, "HEAD~"]);
        }
        std::fs::create_dir(repo.join("b")).unwrap();
        std::fs::write(repo.join("b/file"), "new\n").unwrap();
        git(repo, &["add", "."]);
        git(repo, &["commit", "-q", "-m", "feat: add b"]);
        let text = stderr(&bump(repo, &[]));
        assert!(run(repo, printed_command(&text)), "{text}");
        assert_eq!(git(remote, &["tag"]), tags);
    }
}

#[test]
fn the_refusal_names_the_remote_and_runs_no_hook() {
    for (config, _) in MODES {
        let Fixture { repo, .. } = &fixture(config);
        let hook = "! touch .git/pre-bump-ran\n";
        std::fs::write(repo.join(".githooks/pre-bump.hooks"), hook).unwrap();
        git(repo, &["add", "."]);
        git(repo, &["commit", "-q", "-m", "chore: add a hook"]);
        git(repo, &["config", "push.recurseSubmodules", "only"]);
        let output = bump(repo, &["--push", "other", "--format", "json"]);
        let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let text = json.to_string();
        assert!(text.contains("GITSTD-GIT-OPERATION"), "{text}");
        assert!(text.contains("cannot push to other: "), "{text}");
        assert!(!repo.join(".git/pre-bump-ran").exists(), "{text}");
    }
}
