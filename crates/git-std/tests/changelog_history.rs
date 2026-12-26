//! The commits and the compare link of each release in the full changelog.

mod changelog_support;
use changelog_support::*;

/// `main` has the releases 1.0.0 and 1.1.0, and the branch `maintenance` 1.0.1.
fn repository_with_maintenance() -> tempfile::TempDir {
    let repo = repository(&[]);
    let dir = repo.path();
    commit(dir, 1, "feat: start", "a", "v1.0.0");
    git(dir, 2, &["checkout", "--quiet", "-b", "maintenance"]);
    commit(dir, 2, "fix: m1", "m", "v1.0.1");
    git(dir, 3, &["checkout", "--quiet", "main"]);
    commit(dir, 3, "feat: main1", "a", "v1.1.0");
    repo
}

fn merge(dir: &std::path::Path, hour: u32) {
    let merge = ["merge", "--quiet", "--no-ff", "--no-edit", "maintenance"];
    git(dir, hour, &merge);
}

#[test]
fn each_commit_is_in_one_release_before_and_after_a_merge() {
    let repo = repository_with_maintenance();
    let dir = repo.path();
    git(dir, 4, &["checkout", "--quiet", "maintenance"]);
    commit(dir, 4, "fix: m2", "m", "v1.0.2");
    git(dir, 5, &["checkout", "--quiet", "main"]);
    let [text, _] = succeeds(dir, &["changelog", "--full"]);
    let released = [
        ("1.0.2", "m2"),
        ("1.1.0", "main1"),
        ("1.0.1", "m1"),
        ("1.0.0", "start"),
    ];
    assert_sections(&text, &released);
    assert_eq!(link(&text, "1.0.2"), Some("v1.0.1...v1.0.2"));
    assert_eq!(link(&text, "1.1.0"), Some("v1.0.0...v1.1.0"));
    assert_eq!(link(&text, "1.0.1"), Some("v1.0.0...v1.0.1"));
    assert_eq!(link(&text, "1.0.0"), None);

    merge(dir, 6);
    commit(dir, 7, "feat: main2", "a", "v1.2.0");
    commit(dir, 8, "feat: main3", "a", "");
    let [text, _] = succeeds(dir, &["changelog", "--full"]);
    let new = [("Unreleased", "main3"), ("1.2.0", "main2")];
    assert_sections(&text, &[&new[..], &released].concat());
    // The newest release in the history of 1.2.0.
    assert_eq!(link(&text, "1.2.0"), Some("v1.0.2...v1.2.0"));
}

/// Neither release contains the other, and the commits have the same date.
#[test]
fn releases_with_the_same_date() {
    let repo = repository(&[]);
    let dir = repo.path();
    commit(dir, 1, "feat: start", "a", "v1.0.0");
    git(dir, 1, &["checkout", "--quiet", "-b", "maintenance"]);
    commit(dir, 1, "fix: m1", "m", "v1.0.1");
    git(dir, 1, &["checkout", "--quiet", "main"]);
    commit(dir, 1, "feat: main1", "a", "v1.1.0");
    merge(dir, 1);
    commit(dir, 1, "feat: main2", "a", "v1.2.0");
    let [text, _] = succeeds(dir, &["changelog", "--full"]);
    let mut found = sections(&text);
    assert_eq!(found.remove(0), ("1.2.0".into(), vec!["main2".into()]));
    assert_eq!(found.pop().unwrap(), ("1.0.0".into(), vec!["start".into()]));
    found.sort();
    let one = |name: &str, entry: &str| (name.to_string(), vec![entry.to_string()]);
    assert_eq!(found, [one("1.0.1", "m1"), one("1.1.0", "main1")]);
}

/// The tags do not fit on a command line of Windows, or in the buffer of a pipe.
#[test]
fn a_repository_can_have_many_releases() {
    let repo = repository(&[]);
    let dir = repo.path();
    let mut import = String::new();
    for i in 1..=2000 {
        let message = format!("feat: change{i}");
        import.push_str(&format!(
            "commit refs/heads/main\nmark :{i}\ncommitter T <t@example.com> {} +0000\ndata {}\n\
             {message}\n\nreset refs/tags/v0.{i}.0\nfrom :{i}\n\n",
            1_700_000_000 + i,
            message.len(),
        ));
    }
    std::fs::write(dir.join("import"), import).unwrap();
    let status = std::process::Command::new("git")
        .args(["fast-import", "--quiet"])
        .stdin(std::fs::File::open(dir.join("import")).unwrap())
        .current_dir(dir)
        .status();
    assert!(status.unwrap().success());
    let [text, _] = succeeds(dir, &["changelog", "--full"]);
    let found = sections(&text);
    assert_eq!(found.len(), 2000);
    for (i, (name, entries)) in found.iter().enumerate() {
        let number = 2000 - i;
        assert_eq!(*name, format!("0.{number}.0"));
        assert_eq!(*entries, [format!("change{number}")]);
    }
}

/// A release shows the notes about breaking changes and the author date of its commit.
#[test]
fn a_release_has_the_notes_and_the_date_of_its_commit() {
    let repo = repository(&[]);
    let dir = repo.path();
    commit(dir, 1, "feat: start", "a", "");
    let author_date = ["--amend", "--no-edit", "--date=2025-12-24T12:00:00Z"];
    git(dir, 1, &[&["commit", "--quiet"], &author_date[..]].concat());
    git(dir, 1, &["tag", "v1.0.0"]);
    let message = "feat!: next\n\nBREAKING CHANGE: the old\nname is gone";
    commit(dir, 25, message, "a", "v2.0.0");
    commit(dir, 49, "feat: last", "a", "");
    let [text, _] = succeeds(dir, &["changelog", "--full"]);
    for heading in [
        "## Unreleased (2026-01-03)\n",
        "## [2.0.0] (2026-01-02)\n",
        "## 1.0.0 (2025-12-24)\n",
    ] {
        assert!(text.contains(heading), "{heading}: {text}");
    }
    let (_, notes) = text.split_once("### BREAKING CHANGES\n").unwrap();
    assert!(notes.contains("the old"), "{text}");
    assert!(notes.contains("name is gone"), "{text}");
}

/// The committer dates do not show the order: 1.0.1 is older than its parent.
#[test]
fn a_release_with_a_date_before_its_parent() {
    let repo = repository(&[]);
    let dir = repo.path();
    commit(dir, 5, "feat: start", "a", "v1.0.0");
    commit(dir, 8, "feat: middle", "a", "");
    git(dir, 3, &["checkout", "--quiet", "-b", "maintenance"]);
    commit(dir, 3, "fix: m1", "m", "v1.0.1");
    git(dir, 9, &["checkout", "--quiet", "main"]);
    commit(dir, 9, "feat: main1", "a", "v1.1.0");
    let [text, _] = succeeds(dir, &["changelog", "--full"]);
    for version in ["1.0.1", "1.1.0"] {
        let expected = format!("v1.0.0...v{version}");
        assert_eq!(link(&text, version), Some(expected.as_str()), "{text}");
    }
}
