//! How `git std changelog --range` reads a range, and what it shares with
//! `git std lint --range`.

use std::path::Path;
use std::process::Output;

fn git(dir: &Path, args: &[&str]) -> String {
    git_at(dir, "2026-01-01T12:00:00Z", args)
}

fn git_at(dir: &Path, date: &str, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_DATE", date)
        .env("GIT_COMMITTER_DATE", date)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap().trim().to_string()
}

fn std_command(dir: &Path, args: &[&str]) -> Output {
    assert_cmd::Command::cargo_bin("git-std")
        .unwrap()
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_STD_NO_UPDATE_CHECK", "1")
        .current_dir(dir)
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}

/// The tags `v1.0.0` and `v1.1.0`, with one commit between them. The branch `main`
/// is at `v1.1.0`.
fn repository() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    git(path, &["init", "-q", "-b", "main"]);
    git(path, &["config", "user.name", "Test"]);
    git(path, &["config", "user.email", "test@example.com"]);
    // The section then has a link that shows the start of the range.
    let remote = "https://github.com/acme/demo.git";
    git(path, &["remote", "add", "origin", remote]);
    git(path, &["commit", "-q", "--allow-empty", "-m", "feat: a"]);
    git(path, &["tag", "-a", "v1.0.0", "-m", "x"]);
    let commit = ["commit", "-q", "--allow-empty", "-m", "chore: b"];
    git_at(path, "2026-02-03T12:00:00Z", &commit);
    git(path, &["tag", "-a", "v1.1.0", "-m", "x"]);
    dir
}

#[test]
fn a_range_that_ends_at_a_tagged_commit_is_a_release() {
    let dir = repository();
    let path = dir.path();
    // `--full` does not use this tag either.
    git(path, &["tag", "a-latest"]);
    let expected = std_command(path, &["changelog", "--range", "v1.0.0..v1.1.0"]);
    let section = text(&expected.stdout);
    let heading = "## [1.1.0] (2026-02-03)\n";
    assert!(section.starts_with(heading), "{section}");
    let link = "https://github.com/acme/demo/compare/v1.0.0...v1.1.0\n";
    assert!(section.contains(link), "{section}");
    let commit = git(path, &["rev-parse", "HEAD"]);
    let tag_object = git(path, &["rev-parse", "v1.1.0"]);
    for end in [
        "tags/v1.1.0",
        "refs/tags/v1.1.0",
        "HEAD",
        "",
        "main",
        ":/chore",
        &commit,
        &tag_object,
    ] {
        for start in ["v1.0.0", "tags/v1.0.0"] {
            let range = format!("{start}..{end}");
            let output = std_command(path, &["changelog", "--range", &range]);
            assert_eq!(text(&output.stdout), section, "{range}: {output:?}");
        }
    }
}

#[test]
fn a_named_tag_wins_over_another_tag_of_the_commit() {
    let dir = repository();
    git(dir.path(), &["tag", "latest"]);
    let output = std_command(dir.path(), &["changelog", "--range", "v1.0.0..latest"]);
    assert!(
        text(&output.stdout).starts_with("## [latest] ("),
        "{output:?}"
    );
    // Git takes the tag if a branch has the same name.
    git(dir.path(), &["branch", "latest"]);
    let with_branch = std_command(dir.path(), &["changelog", "--range", "v1.0.0..latest"]);
    assert_eq!(text(&with_branch.stdout), text(&output.stdout));
}

#[test]
fn the_configured_tag_prefix_selects_the_tag_of_the_end() {
    let dir = repository();
    let path = dir.path();
    let config = "[versioning]\ntag_prefix = \"app-\"\n";
    std::fs::write(path.join(".git-std.toml"), config).unwrap();
    git(path, &["tag", "app-1.1.0"]);
    let output = std_command(path, &["changelog", "--range", "v1.0.0..HEAD"]);
    let section = text(&output.stdout);
    assert!(section.starts_with("## [app-1.1.0] ("), "{section}");
}

#[test]
fn an_omitted_end_is_the_checked_out_commit() {
    let dir = repository();
    let path = dir.path();
    git(path, &["checkout", "-q", "v1.0.0"]);
    let output = std_command(path, &["changelog", "--range", "..v1.1.0"]);
    let expected = std_command(path, &["changelog", "--range", "HEAD..v1.1.0"]);
    assert!(text(&output.stdout).contains("## [1.1.0]"), "{output:?}");
    assert_eq!(text(&output.stdout), text(&expected.stdout));
}

#[test]
fn a_range_has_two_ends() {
    let dir = repository();
    for range in ["v1.0.0", "v1.0.0...v1.1.0"] {
        let output = std_command(dir.path(), &["changelog", "--range", range]);
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        let error = text(&output.stderr);
        assert!(error.contains("range must have the form A..B"), "{error}");
    }
}

#[test]
fn a_range_and_the_full_changelog_exclude_each_other() {
    let dir = repository();
    let output = std_command(
        dir.path(),
        &["changelog", "--full", "--range", "v1.0.0..v1.1.0"],
    );
    assert_eq!(output.status.code(), Some(2), "{output:?}");
}

#[test]
fn lint_and_changelog_agree_on_an_empty_range() {
    let dir = repository();
    let path = dir.path();
    let run = |range: &str| {
        ["lint", "changelog"].map(|command| {
            let output = std_command(path, &[command, "--range", range]);
            (output.status.code(), text(&output.stderr))
        })
    };

    // The ends are in the wrong order.
    let [lint, changelog] = run("v1.1.0..v1.0.0");
    assert_eq!(lint, changelog);
    assert_eq!(lint.0, Some(1));
    assert!(
        lint.1.contains("range 'v1.1.0..v1.0.0' is empty"),
        "{lint:?}"
    );
    assert!(
        lint.1.contains("did you mean 'v1.0.0..v1.1.0'?"),
        "{lint:?}"
    );

    // The checked-out commit is behind the start.
    git(path, &["checkout", "-q", "-b", "old", "v1.0.0"]);
    for end in ["HEAD", "", "@", "old", "v1.0.0"] {
        for (code, error) in run(&format!("main..{end}")) {
            assert_eq!(code, Some(0), "{end}: {error}");
            assert!(!error.contains("did you mean"), "{end}: {error}");
        }
    }
}

#[test]
fn the_start_can_be_any_name_of_a_release() {
    let dir = repository();
    let path = dir.path();
    let expected = std_command(path, &["changelog", "--range", "v1.0.0..v1.1.0"]);
    let start = git(path, &["rev-parse", "v1.0.0^{commit}"]);
    for start in [start.as_str(), "HEAD~1"] {
        let range = format!("{start}..HEAD");
        let output = std_command(path, &["changelog", "--range", &range]);
        assert_eq!(text(&output.stdout), text(&expected.stdout), "{range}");
    }
}

/// A link needs two tags, and the maintenance line is about a complete release.
#[test]
fn a_part_of_a_release_has_no_link_and_no_maintenance_line() {
    let dir = repository();
    let path = dir.path();
    git(
        path,
        &["commit", "-q", "--allow-empty", "-m", "feat: login"],
    );
    git(
        path,
        &["commit", "-q", "--allow-empty", "-m", "chore: release"],
    );
    git(path, &["tag", "v1.2.0"]);

    let output = std_command(path, &["changelog", "--range", "HEAD~1..HEAD"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(text(&output.stdout), "");
    let message = text(&output.stderr);
    assert!(
        message.contains("no conventional commits found"),
        "{message}"
    );

    git(path, &["commit", "-q", "--allow-empty", "-m", "feat: c"]);
    git(path, &["commit", "-q", "--allow-empty", "-m", "feat: d"]);
    git(path, &["tag", "v1.3.0"]);
    git(path, &["commit", "-q", "--allow-empty", "-m", "feat: e"]);
    for (range, heading) in [
        ("v1.3.0~1..v1.3.0", "## 1.3.0 ("),
        ("v1.2.0..HEAD", "## HEAD ("),
        ("HEAD~2..HEAD", "## HEAD ("),
        ("refs/tags/v1.1.0..refs/tags/v1.2.0~1", "## 1.2.0~1 ("),
    ] {
        let output = std_command(path, &["changelog", "--range", range]);
        let section = text(&output.stdout);
        assert!(section.starts_with(heading), "{range}: {section}");
        assert!(!section.contains("/compare/"), "{range}: {section}");
    }
}

#[test]
fn the_highest_version_of_a_commit_names_the_release() {
    let dir = repository();
    let path = dir.path();
    git(path, &["commit", "-q", "--allow-empty", "-m", "feat: c"]);
    git(path, &["tag", "v1.2.0-rc.1"]);
    git(path, &["tag", "v1.2.0"]);
    for args in [
        &["changelog", "--range", "v1.1.0..HEAD"][..],
        &["changelog", "--full"],
    ] {
        let output = text(&std_command(path, args).stdout);
        assert!(output.contains("## [1.2.0] ("), "{args:?}: {output}");
        assert!(!output.contains("rc.1"), "{args:?}: {output}");
    }
}

/// The new section could have fewer entries, so it does not replace the old one.
#[test]
fn a_release_is_not_written_twice() {
    for (tag, prefix, heading) in [
        ("v1.2.0", "v", "## [1.2.0](https://x) (2026-01-01)"),
        ("v1.2.0", "v", "## 1.2.0 (2026-01-01)"),
        ("app-1.2.0", "app-", "## 1.2.0 (2026-01-01)"),
        ("v1.2.0", "app-", "## 1.2.0 (2026-01-01)"),
        ("app-1.2.0", "app-", "## [app-1.2.0] (2026-01-01)"),
        ("1.2.0", "v", "## v1.2.0"),
    ] {
        let dir = repository();
        let path = dir.path();
        let config = format!("[versioning]\ntag_prefix = \"{prefix}\"\n");
        std::fs::write(path.join(".git-std.toml"), config).unwrap();
        git(path, &["commit", "-q", "--allow-empty", "-m", "feat: c"]);
        git(path, &["tag", tag]);
        let changelog = path.join("CHANGELOG.md");
        let existing = format!("# Changelog\n\n{heading}\n\n- c\n");
        std::fs::write(&changelog, &existing).unwrap();

        let output = std_command(path, &["changelog", "--range", "v1.1.0..HEAD", "-w"]);
        assert_eq!(output.status.code(), Some(1), "{heading}: {output:?}");
        let error = text(&output.stderr);
        assert!(error.contains("CHANGELOG.md already has"), "{error}");
        assert_eq!(std::fs::read_to_string(&changelog).unwrap(), existing);

        // Another version is not the same release, and a comment has no sections.
        for other in [
            existing.replace("1.2.0", "1.2.0-rc.1"),
            format!("# Changelog\n\n<!--\n{heading}\n-->\n"),
        ] {
            std::fs::write(&changelog, &other).unwrap();
            let output = std_command(path, &["changelog", "--range", "v1.1.0..HEAD", "-w"]);
            assert_eq!(output.status.code(), Some(0), "{other}: {output:?}");
        }
    }
}

/// The prefix can start with `v`, and a link needs the complete name of each tag.
#[test]
fn a_tag_keeps_a_prefix_other_than_v() {
    for prefix in ["version-", "app-"] {
        let dir = repository();
        let path = dir.path();
        let config = format!("[versioning]\ntag_prefix = \"{prefix}\"\n");
        std::fs::write(path.join(".git-std.toml"), config).unwrap();
        for version in ["2.0.0", "2.1.0"] {
            let commit = ["commit", "-q", "--allow-empty", "-m", "feat: c"];
            git(path, &commit);
            git(path, &["tag", &format!("{prefix}{version}")]);
        }
        let range = format!("{prefix}2.0.0..HEAD");
        for args in [
            &["changelog", "--range", &range][..],
            &["changelog", "--full"],
        ] {
            let output = text(&std_command(path, args).stdout);
            let heading = format!("## [{prefix}2.1.0] (");
            assert!(output.contains(&heading), "{args:?}: {output}");
            let link = format!("/compare/{prefix}2.0.0...{prefix}2.1.0\n");
            assert!(output.contains(&link), "{args:?}: {output}");
        }
    }
}

/// Only a range that needs the tags reports a tag that Git cannot read.
#[test]
fn an_empty_range_does_not_read_the_tags() {
    let dir = repository();
    let path = dir.path();
    let broken = path.join(".git/refs/tags/broken");
    std::fs::write(broken, "1234567890123456789012345678901234567890\n").unwrap();
    let empty = std_command(path, &["changelog", "--range", "HEAD..HEAD"]);
    assert_eq!(empty.status.code(), Some(0), "{empty:?}");
    let output = std_command(path, &["changelog", "--range", "v1.0.0..HEAD"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert_eq!(text(&output.stdout), "", "{output:?}");
    // The rest of the message is from Git, and differs between its versions.
    assert!(text(&output.stderr).starts_with("error: "), "{output:?}");
}
