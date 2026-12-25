//! A changelog has one generated "Unreleased" section, and the text that git-std
//! did not write stays in the file.

use std::path::Path;

/// No settings of the user, and fixed dates.
const GIT_ENVIRONMENT: [(&str, &str); 4] = [
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
    ("GIT_AUTHOR_DATE", "2026-01-01T12:00:00Z"),
    ("GIT_COMMITTER_DATE", "2026-01-01T12:00:00Z"),
];

const GITHUB: &str = "https://github.com/owner/repo.git";
const GITLAB: &str = "https://gitlab.com/owner/repo.git";

const RELEASED: &str = "## 1.0.0 (2025-12-01)\n\n### Features\n\n- start (aaa1111)\n";

fn git(dir: &Path, args: &[&str]) {
    let output = std::process::Command::new("git")
        .args(args)
        .envs(GIT_ENVIRONMENT)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}: {output:?}");
}

fn git_std(dir: &Path, args: &[&str]) {
    let output = assert_cmd::Command::cargo_bin("git-std")
        .unwrap()
        .args(args)
        .envs(GIT_ENVIRONMENT)
        .env("GIT_STD_NO_UPDATE_CHECK", "1")
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(output.status.success(), "{args:?}: {output:?}");
}

/// A repository with the tag `v1.0.0`, the changelog `text` and a commit with
/// `message` after the tag.
fn repository(remote: Option<&str>, text: &str, message: &str) -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    let dir = repo.path();
    git(dir, &["init", "-q", "-b", "main"]);
    git(dir, &["config", "user.name", "Test"]);
    git(dir, &["config", "user.email", "test@example.com"]);
    git(dir, &["config", "core.autocrlf", "false"]);
    if let Some(url) = remote {
        git(dir, &["remote", "add", "origin", url]);
    }
    std::fs::write(dir.join("CHANGELOG.md"), text).unwrap();
    git(dir, &["add", "."]);
    git(dir, &["commit", "-q", "-m", "feat: start"]);
    git(dir, &["tag", "v1.0.0"]);
    git(dir, &["commit", "-q", "--allow-empty", "-m", message]);
    repo
}

fn changelog(dir: &Path) -> String {
    std::fs::read_to_string(dir.join("CHANGELOG.md")).unwrap()
}

fn count(text: &str, part: &str) -> usize {
    text.matches(part).count()
}

#[test]
fn repeated_runs_give_the_same_file() {
    let intro = format!("# Changelog\n\nAll changes.\n\n- a list\n\n{RELEASED}");
    let crlf = format!("# Changelog\n\n{RELEASED}").replace('\n', "\r\n");
    let texts = [
        format!("# Changelog\n\n{RELEASED}"),
        intro,
        format!("# Another title\n\n{RELEASED}"),
        crlf,
        RELEASED.to_string(),
        String::new(),
    ];
    let note = "fix: repair\n\nBREAKING CHANGE: first line\n## not a heading\nlast line";
    for remote in [None, Some(GITHUB), Some(GITLAB)] {
        for text in &texts {
            for message in ["fix: repair a thing", note] {
                let repo = repository(remote, text, message);
                let dir = repo.path();
                git_std(dir, &["changelog", "-w"]);
                let first = changelog(dir);
                git_std(dir, &["changelog", "-w"]);
                let context = format!("{remote:?} {text:?} {message:?}");
                assert_eq!(changelog(dir), first, "{context}");
                assert_eq!(count(&first, "(2026-01-01)"), 1, "{context}: {first}");
                // Everything of the old file is still there.
                for line in text.lines() {
                    assert!(first.contains(line), "{context}: {line:?} in {first}");
                }
            }
        }
    }
}

#[test]
fn a_bump_replaces_the_generated_sections() {
    for remote in [None, Some(GITHUB)] {
        let repo = repository(
            remote,
            &format!("# Changelog\n\n{RELEASED}"),
            "fix: repair a thing",
        );
        git_std(repo.path(), &["changelog", "-w"]);
        git(repo.path(), &["commit", "-qam", "docs: write changelog"]);
        git_std(repo.path(), &["bump"]);
        let text = changelog(repo.path());
        assert!(!text.contains("Unreleased"), "{remote:?}: {text}");
        assert_eq!(count(&text, "- repair a thing"), 1, "{remote:?}: {text}");
        assert!(text.ends_with(RELEASED), "{remote:?}: {text}");
    }
}

#[test]
fn a_file_keeps_its_title_and_line_ends() {
    let text = format!("# Another title\n\nAbout.\n\n{RELEASED}").replace('\n', "\r\n");
    let repo = repository(None, &text, "fix: repair a thing");
    git_std(repo.path(), &["changelog", "-w"]);
    let written = changelog(repo.path());
    assert!(
        written.starts_with("# Another title\r\n\r\nAbout.\r\n\r\n## Unreleased (2026-01-01)\r\n"),
        "{written:?}"
    );
    assert_eq!(count(&written, "\n"), count(&written, "\r\n"));
    assert!(!written.contains("# Changelog"));
}

#[test]
fn a_package_changelog_with_the_title_of_the_root_has_one_section() {
    let repo = repository(Some(GITHUB), "", "docs: nothing");
    let dir = repo.path();
    let config = "monorepo = true\n[[packages]]\nname = \"api\"\npath = \"api\"\n\
        [packages.changelog]\ntitle = \"Changes of api\"\n";
    std::fs::write(dir.join(".git-std.toml"), config).unwrap();
    std::fs::create_dir(dir.join("api")).unwrap();
    let file = dir.join("api/CHANGELOG.md");
    std::fs::write(&file, format!("# Changelog\n\n{RELEASED}")).unwrap();
    git(dir, &["add", "."]);
    git(dir, &["commit", "-q", "-m", "feat: start api"]);
    git(dir, &["tag", "api@1.0.0"]);
    std::fs::write(dir.join("api/file"), "").unwrap();
    git(dir, &["add", "."]);
    git(dir, &["commit", "-q", "-m", "fix: repair api"]);
    for _ in 0..3 {
        git_std(dir, &["changelog", "--package", "api", "-w"]);
    }
    let text = std::fs::read_to_string(file).unwrap();
    assert_eq!(count(&text, "Unreleased] ("), 1, "{text}");
    assert_eq!(count(&text, "- repair api"), 1, "{text}");
}
