//! The limit of 100 characters for the header, in `git std commit` and `git std lint`.

use assert_cmd::Command;

/// Run `git std` in a new repository with a staged file, which has another change that
/// is not staged. Returns the exit code, the standard output of a command that succeeds or
/// the standard error of one that fails, and the number of commits.
/// A failed command changes nothing.
fn std_command(args: &[&str]) -> (i32, String, usize) {
    let repo = tempfile::tempdir().unwrap();
    let git = |args: &[&str]| {
        let output = std::process::Command::new("git")
            .args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .current_dir(repo.path())
            .output()
            .unwrap();
        String::from_utf8(output.stdout).unwrap()
    };
    git(&["init", "--quiet"]);
    git(&["config", "core.excludesFile", "/dev/null"]);
    git(&["config", "user.name", "Test"]);
    git(&["config", "user.email", "test@test.com"]);
    std::fs::write(repo.path().join("file"), "").unwrap();
    git(&["add", "."]);
    std::fs::write(repo.path().join("file"), "new").unwrap();
    let before = git(&["status", "--porcelain"]);
    let output = Command::cargo_bin("git-std")
        .unwrap()
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .current_dir(repo.path())
        .output()
        .unwrap();
    let commits = git(&["log", "--all", "--format=%s"]).lines().count();
    if !output.status.success() {
        assert_eq!(git(&["status", "--porcelain"]), before);
    }
    let printed = if output.status.success() {
        output.stdout
    } else {
        output.stderr
    };
    let printed = String::from_utf8(printed).unwrap();
    (output.status.code().unwrap(), printed, commits)
}

/// The limit is only for the header.
const BODY: &str = "A body with more than 100 characters, which is normal, because only the first \
    line of a message has this limit.";

/// Commit with a subject after `feat: `, which has 6 characters.
fn commit(subject: &str, dry_run: bool) -> (i32, String, usize) {
    let mut args = vec!["commit", "--all", "--type", "feat", "--message", subject];
    args.extend(["--body", BODY]);
    if dry_run {
        args.push("--dry-run");
    }
    std_command(&args)
}

#[test]
fn a_header_with_100_characters_is_not_cut() {
    for character in ["a", "é", "語"] {
        let subject = character.repeat(94);
        let (code, printed, _) = commit(&subject, true);
        assert_eq!(code, 0, "{printed}");
        assert!(printed.contains(&format!("feat: {subject}\n")), "{printed}");
        assert_eq!(commit(&subject, false).2, 1);
    }
}

/// The message is printed, because it can come from the prompts.
#[test]
fn a_longer_header_stops_the_commit() {
    for character in ["a", "é", "語"] {
        let subject = character.repeat(95);
        for dry_run in [false, true] {
            let (code, printed, commits) = commit(&subject, dry_run);
            assert_eq!((code, commits), (1, 0), "{printed}");
            let error = "header is 101 characters, exceeds maximum of 100";
            assert!(printed.contains(error), "{printed}");
            assert!(printed.contains(&format!("feat: {subject}\n")), "{printed}");
            assert!(printed.contains("A body with more"), "{printed}");
        }
    }
}

#[test]
fn lint_counts_characters() {
    for character in ["a", "é", "語"] {
        for (count, expected) in [(94, 0), (95, 1)] {
            let message = format!("feat: {}\n\n{BODY}", character.repeat(count));
            let (code, printed, _) = std_command(&["lint", "--strict", &message]);
            assert_eq!(code, expected, "{printed}");
            assert_eq!(printed.contains("header is 101 characters"), expected == 1);
        }
    }
}
