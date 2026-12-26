//! `git std changelog --range -w` keeps the unreleased changes that are not in the range.

mod changelog_support;
use changelog_support::*;

/// The tags v1.0.0 and v1.1.0, then two commits.
fn released() -> tempfile::TempDir {
    let repo = repository(&[]);
    let dir = repo.path();
    commit(dir, 1, "feat: one", "a", "v1.0.0");
    commit(dir, 2, "feat: two", "a", "v1.1.0");
    commit(dir, 3, "feat: three", "a", "");
    commit(dir, 4, "feat: four", "a", "");
    repo
}

#[test]
fn unreleased_changes_outside_the_range_stay() {
    for (range, expected) in [
        (
            "v1.0.0..v1.1.0",
            &[("Unreleased", "four three"), ("1.1.0", "two")][..],
        ),
        (
            "v1.1.0..HEAD~1",
            &[("Unreleased", "four"), ("HEAD~1", "three")],
        ),
        ("v1.1.0..HEAD", &[("HEAD", "four three")]),
    ] {
        let repo = released();
        let dir = repo.path();
        succeeds(dir, &["changelog", "-w"]);
        succeeds(dir, &["changelog", "--range", range, "-w"]);
        let text = read(dir, "CHANGELOG.md");
        assert_sections(&text, expected);
        assert!(text.starts_with("# Changelog\n\n## "), "{text}");
        let expected = (expected.len() == 2).then_some("v1.1.0...HEAD");
        assert_eq!(link(&text, "Unreleased"), expected, "{text}");
    }
}

#[test]
fn a_target_that_the_unreleased_section_uses_stays() {
    let repo = released();
    let dir = repo.path();
    let message = "feat!: five\n\nBREAKING CHANGE: see the [guide]";
    commit(dir, 5, message, "a", "");
    succeeds(dir, &["changelog", "-w"]);
    let target = "[guide]: https://example.com/guide\n";
    write(
        dir,
        "CHANGELOG.md",
        &(read(dir, "CHANGELOG.md") + "\n" + target),
    );
    succeeds(dir, &["changelog", "--range", "v1.0.0..v1.1.0", "-w"]);
    let text = read(dir, "CHANGELOG.md");
    assert!(text.contains("see the [guide]\n"), "{text}");
    assert_eq!(text.matches(target).count(), 1, "{text}");
}

/// The end of the range is a release that is not in the history of `HEAD`.
#[test]
fn a_range_on_another_branch() {
    let repo = released();
    let dir = repo.path();
    git(
        dir,
        5,
        &["checkout", "--quiet", "-b", "maintenance", "v1.0.0"],
    );
    commit(dir, 5, "fix: five", "b", "v1.0.1");
    git(dir, 6, &["checkout", "--quiet", "main"]);
    succeeds(dir, &["changelog", "-w"]);
    succeeds(dir, &["changelog", "--range", "v1.0.0..v1.0.1", "-w"]);
    let text = read(dir, "CHANGELOG.md");
    assert_sections(&text, &[("Unreleased", "four three"), ("1.0.1", "five")]);
}

#[test]
fn a_file_without_a_generated_section_gets_none() {
    let by_hand = "# Changelog\n\n## [Unreleased]\n\n- by hand\n";
    let old = "# Changelog\n\n## 1.0.0 (2026-01-01)\n\n- one\n\n\
        ## Unreleased (2026-01-01)\n\n- text\n";
    for (text, others) in [
        ("", &[][..]),
        (by_hand, &[("Unreleased", "by hand")]),
        (old, &[("1.0.0", "one"), ("Unreleased", "text")]),
    ] {
        let repo = released();
        let dir = repo.path();
        write(dir, "CHANGELOG.md", text);
        succeeds(dir, &["changelog", "--range", "v1.0.0..v1.1.0", "-w"]);
        let changelog = read(dir, "CHANGELOG.md");
        assert_sections(&changelog, &[&[("1.1.0", "two")], others].concat());
    }
}

/// A formatter can write empty lines between the notes.
#[test]
fn notes_with_empty_lines_between_them_are_not_repeated() {
    let repo = released();
    let dir = repo.path();
    for (hour, name) in [(5, "five"), (6, "six")] {
        let message = format!("feat!: {name}\n\nBREAKING CHANGE: note {name}");
        commit(dir, hour, &message, "a", "");
    }
    succeeds(dir, &["changelog", "-w"]);
    let text = read(dir, "CHANGELOG.md");
    let loose = text.replace("- note six\n", "- note six\n\n");
    assert_ne!(loose, text);
    write(dir, "CHANGELOG.md", &loose);
    succeeds(dir, &["changelog", "--range", "v1.0.0..v1.1.0", "-w"]);
    let text = read(dir, "CHANGELOG.md");
    assert_eq!(text.matches("- note six\n").count(), 1, "{text}");
}

#[test]
fn the_start_of_the_file_does_not_change_the_result() {
    for start in ["\u{feff}", "---\nlayout: page\n---\n\n"] {
        let repo = released();
        let dir = repo.path();
        succeeds(dir, &["changelog", "-w"]);
        let text = start.to_string() + &read(dir, "CHANGELOG.md");
        write(dir, "CHANGELOG.md", &text);
        succeeds(dir, &["changelog", "--range", "v1.0.0..v1.1.0", "-w"]);
        let text = read(dir, "CHANGELOG.md");
        assert!(text.starts_with(&format!("{start}# Changelog\n")), "{text}");
        assert_sections(&text, &[("Unreleased", "four three"), ("1.1.0", "two")]);
    }
}

#[test]
fn the_link_has_the_configured_prefix() {
    let config = "[versioning]\ntag_prefix = \"app-\"\n";
    let repo = repository(&[(".git-std.toml", config)]);
    let dir = repo.path();
    commit(dir, 1, "feat: one", "a", "app-1.0.0");
    commit(dir, 2, "feat: two", "a", "app-1.1.0");
    commit(dir, 3, "feat: three", "a", "");
    succeeds(dir, &["changelog", "-w"]);
    succeeds(dir, &["changelog", "--range", "app-1.0.0..app-1.1.0", "-w"]);
    let text = read(dir, "CHANGELOG.md");
    assert_eq!(
        link(&text, "Unreleased"),
        Some("app-1.1.0...HEAD"),
        "{text}"
    );
}
