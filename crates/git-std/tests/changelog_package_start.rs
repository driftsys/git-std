//! The start of the unreleased changes of a package.

mod changelog_support;
use changelog_support::*;

fn package(settings: &str, of_package: &str) -> tempfile::TempDir {
    let config = format!(
        "monorepo = true\n{settings}\n[[packages]]\nname = \"core\"\npath = \"core\"\n{of_package}\n"
    );
    repository(&[(".git-std.toml", &config)])
}

const CALVER: &str = "scheme = \"calver\"\n[versioning]\ncalver_format = \"YYYY.0M.PATCH\"";

#[test]
fn a_range_or_the_full_history_of_a_package_is_an_error() {
    let repo = package("", "");
    let dir = repo.path();
    commit(dir, 1, "feat: one", "core/a", "");
    for option in [&["--range", "a..b"][..], &["--full"]] {
        let args = [&["changelog", "--package", "core", "-w"], option].concat();
        let output = git_std(dir, &args);
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        let error = String::from_utf8(output.stderr).unwrap();
        assert!(error.contains("cannot be used with"), "{error}");
        assert!(!dir.join("core/CHANGELOG.md").exists());
    }
}

#[test]
fn the_start_is_the_release_that_the_bump_uses() {
    let global = CALVER.replace("scheme = \"calver\"\n", "");
    for (settings, of_package, first, second) in [
        (CALVER, "", "2026.01.0", "2026.02.0"),
        // With two digits, the order of the text is not the one of the version.
        (CALVER, "", "2026.01.9", "2026.01.10"),
        // Only the package has the scheme.
        (&global, "scheme = \"calver\"", "2026.01.0", "2026.02.0"),
        (
            "scheme = \"calver\"",
            "scheme = \"semver\"",
            "1.9.0",
            "1.10.0",
        ),
        ("", "", "1.9.0", "1.10.0"),
        // The scheme changed.
        (CALVER, "", "3000.1.0", "2026.02.0"),
    ] {
        let repo = package(settings, of_package);
        let dir = repo.path();
        commit(dir, 1, "feat: one", "core/a", &format!("core@{first}"));
        commit(dir, 2, "feat: two", "core/a", &format!("core@{second}"));
        // The tag of another package, and one that is not a version.
        git(dir, 3, &["tag", "-a", "-m", "x", "core-x@9.0.0"]);
        git(dir, 3, &["tag", "-a", "-m", "x", "core@latest", "HEAD~1"]);
        commit(dir, 4, "feat: three", "core/a", "");
        let [text, _] = succeeds(dir, &["changelog", "--package", "core"]);
        assert_sections(&text, &[("Unreleased", "three")]);
        let expected = format!("core@{second}...HEAD");
        assert_eq!(link(&text, "Unreleased"), Some(expected.as_str()), "{text}");
        succeeds(dir, &["bump"]);
        let released = sections(&read(dir, "core/CHANGELOG.md"));
        assert_eq!(released[0].1, ["three"], "{released:?}");
    }
}

/// `core-2-2026.02.0` starts with `core-` too. Without a separator, `core2` is also the
/// start of `core2026.01.0`.
#[test]
fn a_calver_tag_of_a_package_with_a_longer_name_does_not_count() {
    for separator in ["-", ""] {
        let template = format!("tag_template = \"{{name}}{separator}{{version}}\"");
        let other = format!("core{separator}2");
        let repo = package(
            &format!("{CALVER}\n{template}"),
            &format!("[[packages]]\nname = \"{other}\"\npath = \"{other}\""),
        );
        let dir = repo.path();
        let first = format!("core{separator}2026.01.0");
        commit(dir, 1, "feat: one", "core/a", &first);
        commit(dir, 2, "feat: two", "core/a", "");
        let tag = format!("{other}{separator}2026.02.0");
        commit(dir, 3, "feat: other", &format!("{other}/a"), &tag);
        let [text, _] = succeeds(dir, &["changelog", "--package", "core"]);
        assert_sections(&text, &[("Unreleased", "two")]);
        let start = format!("{first}...HEAD");
        assert_eq!(link(&text, "Unreleased"), Some(start.as_str()), "{text}");
        let [plan, _] = succeeds(dir, &["bump", "--dry-run", "--format", "json"]);
        let plan: serde_json::Value = serde_json::from_str(&plan).unwrap();
        assert_eq!(plan["packages"][0]["previous_version"], "2026.01.0");
        succeeds(dir, &["bump"]);
        let released = sections(&read(dir, "core/CHANGELOG.md"));
        assert_eq!(released[0].1, ["two"], "{released:?}");
    }
}

/// Without a message, a tag has the date of its commit.
#[test]
fn the_newest_calver_tag_can_have_no_message() {
    let repo = package(CALVER, "");
    let dir = repo.path();
    commit(dir, 1, "feat: one", "core/a", "core@2026.01.0");
    commit(dir, 2, "feat: two", "core/a", "");
    git(dir, 2, &["tag", "core@2026.02.0"]);
    commit(dir, 3, "feat: three", "core/a", "");
    let [text, _] = succeeds(dir, &["changelog", "--package", "core"]);
    assert_sections(&text, &[("Unreleased", "three")]);
}

/// `core@2.0.0` is a release of another branch.
#[test]
fn a_release_of_another_branch_does_not_count() {
    let repo = package("", "");
    let dir = repo.path();
    let cargo = "[package]\nname = \"core\"\nversion = \"1.0.0\"\n";
    write(dir, "core/Cargo.toml", cargo);
    commit(dir, 1, "feat: one", "core/a", "core@1.0.0");
    git(dir, 2, &["checkout", "--quiet", "-b", "next"]);
    commit(dir, 2, "feat!: two", "core/b", "core@2.0.0");
    git(dir, 3, &["checkout", "--quiet", "main"]);
    commit(dir, 3, "feat: three", "core/a", "");
    let [text, _] = succeeds(dir, &["changelog", "--package", "core"]);
    assert_eq!(
        link(&text, "Unreleased"),
        Some("core@1.0.0...HEAD"),
        "{text}"
    );
}
