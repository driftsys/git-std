//! `git std init` leaves an existing `.git-std.toml` as it is (#754, #762).

use std::path::Path;

use assert_cmd::Command;

const CONFIG: &str = "# Team rules.\nstrict = true\n";

fn git(dir: &Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap()
}

fn git_std(dir: &Path, args: &[&str]) -> assert_cmd::assert::Assert {
    Command::cargo_bin("git-std")
        .unwrap()
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_STD_HOOKS_ENABLE", "none")
        .args(args)
        .assert()
}

/// A repository with a committed configuration and a scope directory.
fn repo_with_config() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init", "--quiet"]);
    git(root, &["config", "user.name", "Test"]);
    git(root, &["config", "user.email", "test@test.com"]);
    git(root, &["config", "core.excludesFile", "/dev/null"]);
    std::fs::create_dir_all(root.join("crates/x")).unwrap();
    std::fs::write(root.join("crates/x/file"), "x\n").unwrap();
    std::fs::write(root.join(".git-std.toml"), CONFIG).unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "--quiet", "-m", "chore: initialize"]);
    git(root, &["tag", "v1.0.0"]);
    dir
}

fn config(root: &Path) -> String {
    std::fs::read_to_string(root.join(".git-std.toml")).unwrap()
}

#[test]
fn init_accepts_the_same_messages_as_before() {
    let repo = repo_with_config();

    git_std(repo.path(), &["init"]).success();

    assert_eq!(config(repo.path()), CONFIG);
    git_std(repo.path(), &["lint", "feat: a"]).success();
}

#[test]
fn a_bump_after_init_and_a_commit_is_not_refused() {
    let repo = repo_with_config();

    git_std(repo.path(), &["init"]).success();
    git(repo.path(), &["commit", "--quiet", "-m", "feat: set up"]);

    assert_eq!(git(repo.path(), &["status", "--porcelain"]), "");
    git_std(repo.path(), &["bump"]).success();
}

#[test]
fn force_replaces_an_existing_configuration() {
    let repo = repo_with_config();

    git_std(repo.path(), &["init", "--force"]).success();

    let text = config(repo.path());
    assert!(text.starts_with("#:schema "), "{text}");
    assert!(!text.contains("Team rules"), "{text}");
    let staged = git(repo.path(), &["diff", "--cached", "--name-only"]);
    assert!(
        staged.lines().any(|name| name == ".git-std.toml"),
        "{staged}"
    );
}

#[test]
fn init_stops_at_an_attributes_file_that_it_cannot_read() {
    let repo = repo_with_config();
    let file = repo.path().join("sub/.gitattributes");
    std::fs::create_dir(repo.path().join("sub")).unwrap();
    std::fs::write(&file, "*.txt text\n").unwrap();
    git(repo.path(), &["add", "sub/.gitattributes"]);
    // A directory cannot be read as a file, also when the tests run as root.
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir(&file).unwrap();

    git_std(repo.path(), &["init"])
        .code(1)
        .stderr(predicates::str::contains(
            "cannot read sub/.gitattributes: ",
        ));
    assert!(!repo.path().join(".githooks").exists());
}

#[test]
fn refresh_leaves_an_existing_configuration() {
    let repo = repo_with_config();

    git_std(repo.path(), &["init", "--refresh"]).success();

    assert_eq!(config(repo.path()), CONFIG);
    assert_eq!(git(repo.path(), &["status", "--porcelain"]), "");
}

#[test]
fn refresh_creates_and_stages_a_missing_configuration() {
    let repo = repo_with_config();
    git(repo.path(), &["rm", "--quiet", ".git-std.toml"]);
    git(repo.path(), &["commit", "--quiet", "-m", "chore: remove"]);

    git_std(repo.path(), &["init", "--refresh"]).success();

    let status = git(repo.path(), &["status", "--porcelain"]);
    assert_eq!(status, "A  .git-std.toml\n");
}

/// Put a configuration in the repository that cannot be read as text.
fn make_unreadable(root: &Path, is_directory: bool) {
    let path = root.join(".git-std.toml");
    std::fs::remove_file(&path).unwrap();
    if is_directory {
        std::fs::create_dir(path).unwrap();
    } else {
        std::fs::write(path, b"# \xff\n").unwrap();
    }
}

#[test]
fn init_stops_at_a_configuration_that_it_cannot_read() {
    for is_directory in [false, true] {
        for args in [&["init"][..], &["init", "--refresh"]] {
            let repo = repo_with_config();
            make_unreadable(repo.path(), is_directory);

            git_std(repo.path(), args)
                .code(1)
                .stderr(predicates::str::contains("cannot read .git-std.toml: "));

            assert!(!repo.path().join(".githooks").exists(), "{args:?}");
            let hooks_path = std::process::Command::new("git")
                .current_dir(repo.path())
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .args(["config", "core.hooksPath"])
                .output()
                .unwrap();
            assert!(!hooks_path.status.success(), "{args:?}");
        }
    }
}

#[cfg(unix)]
#[test]
fn init_does_not_write_through_a_link_without_a_target() {
    let repo = repo_with_config();
    let path = repo.path().join(".git-std.toml");
    std::fs::remove_file(&path).unwrap();
    std::os::unix::fs::symlink("missing.toml", &path).unwrap();

    for args in [&["init"][..], &["init", "--refresh"]] {
        git_std(repo.path(), args)
            .code(1)
            .stderr(predicates::str::contains("cannot read .git-std.toml"));

        assert!(!repo.path().join("missing.toml").exists(), "{args:?}");
        assert!(!repo.path().join(".githooks").exists(), "{args:?}");
    }
}

#[test]
fn force_replaces_a_configuration_that_is_not_utf8() {
    let repo = repo_with_config();
    make_unreadable(repo.path(), false);

    git_std(repo.path(), &["init", "--force"]).success();

    let text = config(repo.path());
    assert!(text.starts_with("#:schema "), "{text}");
}

fn staged(root: &Path) -> Vec<String> {
    let names = git(root, &["diff", "--cached", "--name-only"]);
    names.lines().map(String::from).collect()
}

#[test]
fn init_stages_an_existing_configuration_only_if_it_is_untracked() {
    for (is_tracked, is_ignored) in [(false, false), (false, true), (true, false)] {
        let repo = repo_with_config();
        let root = repo.path();
        if !is_tracked {
            git(root, &["rm", "--quiet", "--cached", ".git-std.toml"]);
            git(root, &["commit", "--quiet", "-m", "chore: untrack"]);
        }
        if is_ignored {
            std::fs::write(root.join(".git/info/exclude"), ".git-std.toml\n").unwrap();
        }
        let edited = format!("{CONFIG}# Not yet committed.\n");
        std::fs::write(root.join(".git-std.toml"), &edited).unwrap();

        git_std(root, &["init"]).success();

        let is_staged = staged(root).iter().any(|name| name == ".git-std.toml");
        assert_eq!(is_staged, !is_tracked && !is_ignored, "{is_tracked}");
        assert_eq!(config(root), edited);
    }
}

#[test]
fn refresh_does_not_stage_an_existing_untracked_configuration() {
    let repo = repo_with_config();
    let root = repo.path();
    git(root, &["rm", "--quiet", "--cached", ".git-std.toml"]);
    git(root, &["commit", "--quiet", "-m", "chore: untrack"]);

    git_std(root, &["init", "--refresh"]).success();

    assert!(staged(root).is_empty());
}

#[test]
fn the_message_says_whether_the_configuration_was_there() {
    for (args, has_file, expected) in [
        (&["init"][..], false, "created"),
        (&["init", "--refresh"], false, "created"),
        (&["init", "--force"], false, "created"),
        (&["init", "--force"], true, "updated"),
        (&["init"], true, "unchanged"),
    ] {
        let repo = repo_with_config();
        if !has_file {
            std::fs::remove_file(repo.path().join(".git-std.toml")).unwrap();
        }

        let message = format!(".git-std.toml {expected}");
        git_std(repo.path(), args)
            .success()
            .stderr(predicates::str::contains(message));
    }
}
