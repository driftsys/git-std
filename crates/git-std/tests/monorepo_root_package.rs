//! A package in the root of the repository shares its files with the root.

mod changelog_support;
use changelog_support::*;

const CONFIG: &str = "monorepo = true\n\
    [[packages]]\nname = \"rootpkg\"\npath = \".\"\nscheme = \"patch\"\n\
    [[packages]]\nname = \"core\"\npath = \"core\"\n";

/// The package has the release 3.0.0 and the root 1.0.0.
fn released() -> tempfile::TempDir {
    let root =
        "[workspace]\nmembers = [\"core\"]\n[package]\nname = \"rootpkg\"\nversion = \"1.0.0\"\n";
    let core = "[package]\nname = \"core\"\nversion = \"2.0.0\"\n";
    let repo = repository(&[
        (".git-std.toml", CONFIG),
        ("Cargo.toml", root),
        ("core/Cargo.toml", core),
    ]);
    let dir = repo.path();
    commit(dir, 1, "feat: start", "a", "v1.0.0");
    git(dir, 1, &["tag", "-a", "-m", "x", "rootpkg@3.0.0"]);
    git(dir, 1, &["tag", "-a", "-m", "x", "core@2.0.0"]);
    repo
}

/// The lines of the output about `file`, without the space around their columns.
fn lines(output: &str, file: &str) -> Vec<String> {
    let lines = output.lines().map(str::trim);
    let of_file = lines.filter(|line| line.split_whitespace().next() == Some(file));
    of_file
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect()
}

#[test]
fn a_release_of_the_root_and_the_package_has_one_section() {
    let old = "# Changelog\n\n## 3.0.0 (2026-01-01)\n\n- old\n\n## 1.0.0 (2026-01-01)\n\n- old\n";
    for (text, others) in [("", &[][..]), (old, &[("3.0.0", "old"), ("1.0.0", "old")])] {
        let repo = released();
        let dir = repo.path();
        write(dir, "CHANGELOG.md", text);
        git(dir, 2, &["add", "--all"]);
        commit(dir, 2, "fix: more", "a", "");
        let [_, output] = succeeds(dir, &["bump"]);
        assert_eq!(
            git(dir, 3, &["tag", "--points-at"]),
            "rootpkg@3.0.1\nv1.0.1\n"
        );
        let changelog = read(dir, "CHANGELOG.md");
        assert_sections(&changelog, &[&[("1.0.1", "more")], others].concat());
        assert_eq!(link(&changelog, "1.0.1"), Some("v1.0.0...v1.0.1"));
        assert!(read(dir, "Cargo.toml").contains("version = \"1.0.1\""));
        assert_eq!(
            lines(&output, "Cargo.toml"),
            ["Cargo.toml 1.0.0 \u{2192} 1.0.1"],
            "{output}"
        );
        assert_eq!(
            lines(&output, "CHANGELOG.md"),
            ["CHANGELOG.md prepended v1.0.1 section"],
            "{output}"
        );
        assert!(!output.contains("./CHANGELOG.md"), "{output}");
        if text.is_empty() {
            let [full, _] = succeeds(dir, &["changelog", "--full"]);
            assert_eq!(sections(&full)[0], sections(&changelog)[0]);
        }
    }
}

/// A commit with the type `chore` gives no new version of the root.
#[test]
fn a_release_of_the_package_only_has_its_tag_as_heading() {
    let repo = released();
    let dir = repo.path();
    commit(dir, 2, "chore: a", "a", "");
    // A visible change of the package.
    write(
        dir,
        ".git-std.toml",
        &format!("{CONFIG}\n[changelog]\nhidden = []\n[changelog.sections]\nchore = \"Chores\"\n"),
    );
    commit(dir, 3, "chore: b", "a", "");
    let [_, output] = succeeds(dir, &["bump"]);
    assert_eq!(git(dir, 3, &["tag", "--points-at"]), "rootpkg@3.0.1\n");
    let changelog = read(dir, "CHANGELOG.md");
    assert_sections(&changelog, &[("rootpkg@3.0.1", "b a")]);
    assert_eq!(
        link(&changelog, "rootpkg@3.0.1"),
        Some("rootpkg@3.0.0...rootpkg@3.0.1")
    );
    assert_eq!(
        lines(&output, "Cargo.toml"),
        ["Cargo.toml 1.0.0 \u{2192} 3.0.1"],
        "{output}"
    );
    assert_eq!(
        lines(&output, "CHANGELOG.md"),
        ["CHANGELOG.md prepended rootpkg@3.0.1 section"],
        "{output}"
    );
    // The commit of the release is visible too.
    let [full, _] = succeeds(dir, &["changelog", "--full"]);
    let (name, entries) = &sections(&full)[0];
    assert_eq!(name, "rootpkg@3.0.1");
    assert_eq!(entries[1..], ["b", "a"]);
}

#[test]
fn the_full_changelog_keeps_the_unreleased_changes_of_the_root() {
    let repo = released();
    let dir = repo.path();
    commit(dir, 2, "fix: core", "core/a", "");
    commit(dir, 3, "fix: root", "a", "");
    git(dir, 4, &["tag", "rootpkg@3.0.1", "HEAD~2"]);
    succeeds(dir, &["changelog", "--full", "-w"]);
    let text = read(dir, "CHANGELOG.md");
    assert_eq!(
        sections(&text)[0],
        ("Unreleased".into(), vec!["root".into(), "core".into()])
    );
    assert_eq!(
        text.matches("Unreleased (").count() + text.matches("[Unreleased] (").count(),
        1,
        "{text}"
    );
    let [text, _] = succeeds(dir, &["changelog", "--full"]);
    // The section of the root, and the one of `core`.
    assert_eq!(
        sections(&text)
            .iter()
            .filter(|(name, _)| name == "Unreleased")
            .count(),
        2,
        "{text}"
    );
}

#[test]
fn a_bump_without_a_changelog() {
    let repo = released();
    let dir = repo.path();
    commit(dir, 2, "fix: more", "a", "");
    let [_, output] = succeeds(dir, &["bump", "--skip-changelog"]);
    assert!(!dir.join("CHANGELOG.md").exists());
    assert_eq!(lines(&output, "CHANGELOG.md"), [""; 0], "{output}");
}

/// `--full` replaces this file, so it need not read it.
#[test]
fn the_full_changelog_replaces_a_file_that_is_not_text() {
    let repo = released();
    let dir = repo.path();
    std::fs::write(dir.join("CHANGELOG.md"), b"caf\xe9\n").unwrap();
    succeeds(dir, &["changelog", "--full", "-w"]);
    assert!(read(dir, "CHANGELOG.md").starts_with("# Changelog\n"));
}

#[test]
fn the_output_names_each_changelog_with_its_tag() {
    let repo = released();
    let dir = repo.path();
    commit(dir, 2, "fix: core", "core/a", "");
    let [_, output] = succeeds(dir, &["bump"]);
    assert_eq!(
        lines(&output, "core/CHANGELOG.md"),
        ["core/CHANGELOG.md prepended core@2.0.1 section"],
        "{output}"
    );
    assert_eq!(
        lines(&output, "CHANGELOG.md"),
        ["CHANGELOG.md prepended v1.0.1 section"],
        "{output}"
    );
}
