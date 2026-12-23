//! How `git std bump` reads the lines of a lifecycle hook file.

use std::path::Path;

use assert_cmd::Command;

/// Make Git ignore the configuration of the user and of the system.
const NO_USER_CONFIG: [(&str, &str); 2] = [
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
];

const FIX_WARNING: &str = "~ prefix is only supported in pre-commit";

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
    let output = Command::cargo_bin("git-std")
        .unwrap()
        .arg("bump")
        .args(args)
        .envs(NO_USER_CONFIG)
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
        let commands = format!("{prefix}[delete] echo ran > ran.out\n");
        let repo = repo_with_hook("pre-bump", &commands);

        let (code, stderr) = bump(repo.path(), &[]);

        assert_eq!(code, Some(0), "prefix {prefix:?}: {stderr}");
        assert!(
            repo.path().join("ran.out").exists(),
            "prefix {prefix:?}: {stderr}"
        );
        assert!(!stderr.contains("[delete]"), "prefix {prefix:?}: {stderr}");
    }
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
fn a_hook_without_a_fix_command_gives_no_warning() {
    let repo = repo_with_hook("pre-bump", "true\n! true\n? true\n");

    let (code, stderr) = bump(repo.path(), &[]);

    assert_eq!(code, Some(0), "{stderr}");
    assert!(!stderr.contains(FIX_WARNING), "{stderr}");
}
