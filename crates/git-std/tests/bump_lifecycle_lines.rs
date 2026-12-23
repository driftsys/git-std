//! How `git std bump` reads the lines of a lifecycle hook file.

use std::path::Path;

use assert_cmd::Command;

/// Make Git ignore the configuration of the user and of the system.
const NO_USER_CONFIG: [(&str, &str); 2] = [
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
];

const FIX_WARNING: &str = "~ prefix is only supported in pre-commit — treating as !";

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

/// Create a repository that is ready for a bump, with the given hook.
fn repo_with_hook(hook: &str, commands: &str) -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    let path = repo.path();
    git(path, &["init", "--quiet", "--initial-branch=main"]);
    git(path, &["config", "user.name", "Test"]);
    git(path, &["config", "user.email", "test@test.com"]);
    git(path, &["config", "core.excludesFile", "/dev/null"]);
    std::fs::create_dir(path.join(".githooks")).unwrap();
    std::fs::write(path.join(format!(".githooks/{hook}.hooks")), commands).unwrap();
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", "chore: initialize"]);
    git(path, &["tag", "v1.0.0"]);
    git(
        path,
        &["commit", "--quiet", "--allow-empty", "-m", "feat: add"],
    );
    repo
}

/// Run `git std bump` and return its exit code and its stderr.
fn bump(repo: &Path, args: &[&str]) -> (Option<i32>, String) {
    git_std(repo, &[&["bump"], args].concat())
}

/// Run git-std and return its exit code and its stderr.
fn git_std(repo: &Path, args: &[&str]) -> (Option<i32>, String) {
    let output = Command::cargo_bin("git-std")
        .unwrap()
        .args(args)
        .envs(NO_USER_CONFIG)
        .env_remove("GIT_STD_SKIP_HOOKS")
        .current_dir(repo)
        .output()
        .unwrap();
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

#[test]
fn a_trailing_pattern_is_an_argument_of_the_command() {
    let repo = repo_with_hook(
        "post-version",
        "! mkdir dist\n! touch dist/a.txt dist/b.txt\n! git add dist/*\n",
    );

    let (code, stderr) = bump(repo.path(), &[]);

    assert_eq!(code, Some(0), "{stderr}");
    let released = git(repo.path(), &["ls-tree", "-r", "--name-only", "v1.1.0"]);
    assert!(
        released.contains("dist/a.txt\ndist/b.txt\n"),
        "{released}\n{stderr}"
    );
    assert!(stderr.contains("git add dist/*"), "{stderr}");
}

/// `printf` does not expand patterns itself, unlike `git add`.
#[test]
fn the_shell_expands_a_trailing_pattern() {
    let repo = repo_with_hook(
        "post-version",
        "! mkdir dist\n! touch dist/a.txt dist/b.txt\n! [delete] printf '%s\\n' > files.out dist/*\n",
    );

    let (code, stderr) = bump(repo.path(), &[]);

    assert_eq!(code, Some(0), "{stderr}");
    let files = std::fs::read_to_string(repo.path().join("files.out")).unwrap();
    assert_eq!(files, "dist/a.txt\ndist/b.txt\n");
}

/// A pattern that was meant as a filter must not change what a gate checks:
/// `cargo test *.rs` would run no test and pass.
#[test]
fn a_pattern_that_matches_no_file_fails_the_command() {
    let patterns = [
        "*.absent",
        "sub/[x]",
        "*.{absent,missing}",
        "my_dir/x-*.absent",
        "a?*.absent",
    ];
    for prefix in ["", "! ", "~ "] {
        for format in ["text", "json"] {
            for pattern in patterns {
                let case = format!("{prefix}{pattern}, format {format}");
                let commands = format!("{prefix}echo ran > ran.out {pattern}\n");
                let repo = repo_with_hook("pre-bump", &commands);

                let (code, stderr) = bump(repo.path(), &["--format", format]);

                assert_ne!(code, Some(0), "{case}: {stderr}");
                assert!(
                    stderr.contains(&format!("`{pattern}` matches no file")),
                    "{case}: {stderr}"
                );
                assert!(!repo.path().join("ran.out").exists(), "{case}");
                assert_eq!(git(repo.path(), &["tag", "--list"]), "v1.0.0\n", "{case}");
            }
        }
    }
}

#[test]
fn an_advisory_command_without_a_matching_file_is_skipped_with_a_warning() {
    let repo = repo_with_hook(
        "pre-bump",
        "? echo ran > ran.out *.absent\necho next > next.out\n! false\n",
    );

    let (code, stderr) = bump(repo.path(), &[]);

    assert_eq!(code, Some(1), "{stderr}");
    assert!(stderr.contains("`*.absent` matches no file"), "{stderr}");
    assert!(!repo.path().join("ran.out").exists());
    assert!(repo.path().join("next.out").exists());
    assert!(stderr.contains("hook command failed: false"), "{stderr}");
}

/// A pattern can match a directory or a broken symbolic link.
#[cfg(unix)]
#[test]
fn a_pattern_matches_directories_and_broken_links() {
    let repo = repo_with_hook(
        "pre-bump",
        "mkdir -p dirs/a links\nln -s absent links/a\necho > dirs.out dirs/*\necho > links.out links/*\n",
    );

    let (code, stderr) = bump(repo.path(), &[]);

    assert_eq!(code, Some(0), "{stderr}");
    let read = |name| std::fs::read_to_string(repo.path().join(name)).unwrap();
    assert_eq!(read("dirs.out"), "dirs/a\n");
    assert_eq!(read("links.out"), "links/a\n");
}

/// Commands and the check for files use the directory where the bump started.
#[test]
fn a_pattern_is_relative_to_the_start_directory() {
    for (pattern, passes) in [("*.sub", true), ("*.top", false)] {
        let repo = repo_with_hook("pre-bump", &format!("echo > files.out {pattern}\n"));
        let sub = repo.path().join("sub");
        std::fs::create_dir(&sub).unwrap();
        std::fs::write(sub.join("a.sub"), "").unwrap();
        std::fs::write(repo.path().join("a.top"), "").unwrap();
        git(repo.path(), &["add", "."]);
        git(repo.path(), &["commit", "--quiet", "-m", "docs: add files"]);

        let (code, stderr) = bump(&sub, &[]);

        assert_eq!(code == Some(0), passes, "{pattern}: {stderr}");
        assert_eq!(sub.join("files.out").exists(), passes, "{pattern}");
    }
}

/// The check must not run a substitution in the pattern.
#[test]
fn a_substitution_in_a_pattern_runs_once() {
    let repo = repo_with_hook("pre-bump", "echo $(echo>>runs.out)*\n");

    let (code, stderr) = bump(repo.path(), &[]);

    assert_eq!(code, Some(0), "{stderr}");
    let runs = std::fs::read_to_string(repo.path().join("runs.out")).unwrap();
    assert_eq!(runs, "\n");
}

/// Quoted text and options are never file filters.
#[test]
fn quoted_patterns_and_options_need_no_matching_file() {
    let repo = repo_with_hook(
        "pre-bump",
        "echo > quoted.out '*.absent'\necho > option.out --exclude=*.absent\n",
    );

    let (code, stderr) = bump(repo.path(), &[]);

    assert_eq!(code, Some(0), "{stderr}");
    let read = |name| std::fs::read_to_string(repo.path().join(name)).unwrap();
    assert_eq!(read("quoted.out"), "*.absent\n");
    assert_eq!(read("option.out"), "--exclude=*.absent\n");
}

/// The command itself can change the directory or create the files.
#[test]
fn a_semicolon_at_the_end_of_the_line_skips_the_check() {
    let command = "mkdir sub && touch sub/a.dat && cd sub && ls > ../files.out *.dat";
    for (end, passes) in [("", false), (";", true)] {
        let repo = repo_with_hook("pre-bump", &format!("{command}{end}\n"));

        let (code, stderr) = bump(repo.path(), &[]);

        assert_eq!(code == Some(0), passes, "{end:?}: {stderr}");
        assert_eq!(repo.path().join("files.out").exists(), passes, "{end:?}");
        assert_eq!(stderr.contains("matches no file"), !passes, "{stderr}");
    }
}

/// `sh` would read the prefix as a negation, and a failing gate would pass.
#[test]
fn a_prefix_after_the_delete_marker_is_an_error() {
    for line in ["[delete] ! true", "[delete] ! false", "? [delete] ! true"] {
        let repo = repo_with_hook("pre-bump", &format!("{line}\n"));

        let (code, stderr) = bump(repo.path(), &[]);

        assert_eq!(code, Some(1), "{line}: {stderr}");
        assert!(
            stderr.contains("the prefix must come before [delete]"),
            "{line}: {stderr}"
        );
        assert_eq!(git(repo.path(), &["tag", "--list"]), "v1.0.0\n");
    }
}

#[test]
fn a_shell_negation_without_the_delete_marker_is_valid() {
    let repo = repo_with_hook("pre-bump", "! ! false\n");

    let (code, stderr) = bump(repo.path(), &[]);

    assert_eq!(code, Some(0), "{stderr}");
}

/// Only a bump passes the pattern to the command.
#[test]
fn hook_run_uses_the_pattern_of_a_lifecycle_hook_as_a_filter() {
    let repo = repo_with_hook("post-version", "echo ran > ran.out *.absent\n");

    let (code, stderr) = git_std(repo.path(), &["hook", "run", "post-version"]);

    assert_eq!(code, Some(0), "{stderr}");
    assert!(!repo.path().join("ran.out").exists(), "{stderr}");
}

/// The spaces before a word that looks like a pattern can be part of a quoted
/// argument.
#[test]
fn a_command_line_keeps_its_spaces() {
    let repo = repo_with_hook("pre-bump", "printf '%s' > argument.out 'a   [b]'\n");

    let (code, stderr) = bump(repo.path(), &[]);

    assert_eq!(code, Some(0), "{stderr}");
    let argument = std::fs::read_to_string(repo.path().join("argument.out")).unwrap();
    assert_eq!(argument, "a   [b]");
}

#[test]
fn a_delete_marker_has_no_effect() {
    for prefix in ["", "! ", "? ", "~ "] {
        for format in ["text", "json"] {
            let case = format!("prefix {prefix:?}, format {format}");
            let commands = format!("{prefix}[delete] echo ran > ran.out\n");
            let repo = repo_with_hook("pre-bump", &commands);

            let (code, stderr) = bump(repo.path(), &["--format", format]);

            assert_eq!(code, Some(0), "{case}: {stderr}");
            let ran = std::fs::read_to_string(repo.path().join("ran.out")).unwrap();
            assert_eq!(ran, "ran\n", "{case}: {stderr}");
            assert!(!stderr.contains("[delete]"), "{case}: {stderr}");
        }
    }
}

#[test]
fn a_failure_message_leaves_out_the_delete_marker() {
    let repo = repo_with_hook("pre-bump", "? [delete] false\n! [delete] false\n");

    let (code, stderr) = bump(repo.path(), &[]);

    assert_eq!(code, Some(1), "{stderr}");
    assert!(stderr.contains(" false (advisory, exit 1)"), "{stderr}");
    assert!(
        stderr.contains("hook command failed: false (exit 1)"),
        "{stderr}"
    );
    assert!(!stderr.contains("[delete]"), "{stderr}");
}

#[test]
fn a_fix_command_gives_one_warning_and_acts_as_required() {
    for format in ["text", "json"] {
        let repo = repo_with_hook(
            "pre-bump",
            "~ echo first > first.out\n~ false\necho last > last.out\n",
        );

        let (code, stderr) = bump(repo.path(), &["--format", format]);

        assert_ne!(code, Some(0), "{format}: {stderr}");
        assert_eq!(stderr.matches(FIX_WARNING).count(), 1, "{format}: {stderr}");
        assert!(repo.path().join("first.out").exists(), "{format}");
        assert!(!repo.path().join("last.out").exists(), "{format}");
    }
}

#[test]
fn hook_run_gives_the_same_fix_warning() {
    let repo = repo_with_hook("pre-bump", "~ true\n");

    let (code, stderr) = git_std(repo.path(), &["hook", "run", "pre-bump"]);

    assert_eq!(code, Some(0), "{stderr}");
    assert_eq!(stderr.matches(FIX_WARNING).count(), 1, "{stderr}");
}

/// Unlike fix mode in pre-commit, a bump does not stage what `~` changes.
#[test]
fn a_change_of_a_fix_command_is_not_released() {
    let repo = repo_with_hook("post-changelog", "~ echo new > notes.txt\n");
    std::fs::write(repo.path().join("notes.txt"), "old\n").unwrap();
    git(repo.path(), &["add", "notes.txt"]);
    git(repo.path(), &["commit", "--quiet", "-m", "docs: add notes"]);

    let (code, stderr) = bump(repo.path(), &[]);

    assert_eq!(code, Some(0), "{stderr}");
    assert_eq!(git(repo.path(), &["show", "v1.1.0:notes.txt"]), "old\n");
    let notes = std::fs::read_to_string(repo.path().join("notes.txt")).unwrap();
    assert_eq!(notes, "new\n");
}

#[test]
fn a_hook_without_a_fix_command_gives_no_warning() {
    let repo = repo_with_hook("pre-bump", "true\n! true\n? true\n");

    let (code, stderr) = bump(repo.path(), &[]);

    assert_eq!(code, Some(0), "{stderr}");
    assert!(!stderr.contains(FIX_WARNING), "{stderr}");
}

/// Doctor shows the command that a bump runs.
#[test]
fn doctor_shows_the_pattern_as_a_part_of_the_command() {
    let repo = repo_with_hook("post-version", "! git add dist/*\n");

    let (_, stderr) = git_std(repo.path(), &["doctor"]);
    assert!(stderr.contains("git add dist/*"), "{stderr}");

    let output = Command::cargo_bin("git-std")
        .unwrap()
        .args(["doctor", "--format", "json"])
        .envs(NO_USER_CONFIG)
        .current_dir(repo.path())
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains(r#""command":"git add dist/*""#), "{stdout}");
}

/// In a Git hook, the pattern is a filter and not a part of the command.
#[test]
fn doctor_leaves_the_filter_out_of_a_git_hook_command() {
    let repo = repo_with_hook("pre-commit", "! cargo fmt *.rs\n");

    let (_, stderr) = git_std(repo.path(), &["doctor"]);

    assert!(stderr.contains("cargo fmt\n"), "{stderr}");
}
