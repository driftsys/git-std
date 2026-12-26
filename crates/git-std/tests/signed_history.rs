//! With `log.showSignature=true`, Git writes the signature of a commit before its
//! data. This must not change the version, the changelog or the date.
#![cfg(unix)]

use std::path::Path;
use std::process::{Command, Output};

const ENVIRONMENT: [(&str, &str); 5] = [
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
    ("GIT_AUTHOR_DATE", "2026-01-01T12:00:00Z"),
    ("GIT_COMMITTER_DATE", "2026-01-01T12:00:00Z"),
    ("GIT_STD_NO_UPDATE_CHECK", "1"),
];

fn run(command: &mut Command, dir: &Path) -> Output {
    let output = command.envs(ENVIRONMENT).current_dir(dir).output().unwrap();
    assert!(output.status.success(), "{command:?}: {output:?}");
    output
}

fn git(dir: &Path, args: &[&str]) {
    run(Command::new("git").args(args), dir);
}

/// A repository with the tag `v1.0.0` and a signed `feat` commit after it.
fn repository() -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    let dir = repo.path();
    git(dir, &["init", "-q", "-b", "main"]);
    let key = dir.join(".git/key");
    let key = key.to_str().unwrap();
    run(
        Command::new("ssh-keygen").args(["-q", "-t", "ed25519", "-N", "", "-f", key]),
        dir,
    );
    let public_key = std::fs::read_to_string(format!("{key}.pub")).unwrap();
    let signers = dir.join(".git/signers");
    std::fs::write(&signers, format!("test@example.com {public_key}")).unwrap();
    for (name, value) in [
        ("user.name", "Test"),
        ("user.email", "test@example.com"),
        ("gpg.format", "ssh"),
        ("user.signingKey", key),
        ("gpg.ssh.allowedSignersFile", signers.to_str().unwrap()),
        ("log.showSignature", "true"),
    ] {
        git(dir, &["config", name, value]);
    }
    git(
        dir,
        &["commit", "-q", "--allow-empty", "-m", "chore: start"],
    );
    git(dir, &["tag", "v1.0.0"]);
    git(
        dir,
        &[
            "commit",
            "-q",
            "-S",
            "--allow-empty",
            "-m",
            "feat: add a thing",
        ],
    );
    repo
}

fn git_std(dir: &Path, args: &[&str]) -> String {
    let binary = assert_cmd::Command::cargo_bin("git-std").unwrap();
    let output = run(Command::new(binary.get_program()).args(args), dir);
    format!(
        "{}{}",
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap()
    )
}

#[test]
fn signatures_do_not_change_the_changelog() {
    let repo = repository();
    let head = run(Command::new("git").args(["rev-parse", "HEAD"]), repo.path());
    let hash = &String::from_utf8(head.stdout).unwrap()[..7];
    let expected =
        format!("## Unreleased (2026-01-01)\n\n### Features\n\n- add a thing ({hash})\n");
    let text = git_std(repo.path(), &["changelog"]);
    assert!(text.contains(&expected), "{text}");

    git(repo.path(), &["tag", "v9.0.0"]);
    let expected = expected.replace("Unreleased", "9.0.0");
    let text = git_std(repo.path(), &["changelog", "--full"]);
    assert!(text.contains(&expected), "{text}");
}

#[test]
fn signatures_do_not_change_the_release() {
    let repo = repository();
    git(repo.path(), &["config", "commit.gpgSign", "true"]);
    git_std(repo.path(), &["bump", "--no-tag"]);
    // This reads the subject of the signed release commit.
    git_std(repo.path(), &["tag", "HEAD"]);
    let subject = run(
        Command::new("git").args(["log", "-1", "--no-show-signature", "--format=%s%d"]),
        repo.path(),
    );
    let subject = String::from_utf8(subject.stdout).unwrap();
    assert!(subject.contains("chore(release): 1.1.0"), "{subject}");
    assert!(subject.contains("tag: v1.1.0"), "{subject}");
}
