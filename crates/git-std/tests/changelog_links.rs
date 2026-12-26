//! The compare links have the names of the real tags.

mod changelog_support;
use changelog_support::*;

/// In a URL, `#` starts the fragment and `%` starts an escape sequence.
#[test]
fn a_tag_with_special_characters() {
    let repo = repository(&[(".git-std.toml", "[versioning]\ntag_prefix = \"x#%20\"\n")]);
    let dir = repo.path();
    commit(dir, 1, "feat: one", "a", "x#%201.0.0");
    commit(dir, 2, "feat: two", "a", "");
    let [text, _] = succeeds(dir, &["changelog"]);
    let expected = Some("x%23%25201.0.0...HEAD");
    assert_eq!(link(&text, "Unreleased"), expected, "{text}");
}

#[test]
fn a_repository_on_gitlab() {
    let repo = repository(&[]);
    let dir = repo.path();
    let url = "https://gitlab.com/o/r";
    git(dir, 0, &["remote", "set-url", "origin", url]);
    commit(dir, 1, "feat: one", "a", "v1.0.0");
    commit(dir, 2, "feat: two", "a", "v1.1.0");
    let [text, _] = succeeds(dir, &["changelog", "--full"]);
    let expected = format!("\n[1.1.0]: {url}/-/compare/v1.0.0...v1.1.0\n");
    assert!(text.contains(&expected), "{text}");
}

const CARGO: &str = "[package]\nname = \"app\"\nversion = \"1.0.0\"\n";

#[test]
fn a_bump_links_the_tags_with_the_configured_prefix() {
    for prefix in ["v", "", "app-", "version-"] {
        let config = format!("[versioning]\ntag_prefix = \"{prefix}\"\n");
        let repo = repository(&[(".git-std.toml", &config), ("Cargo.toml", CARGO)]);
        let dir = repo.path();
        commit(dir, 1, "feat: start", "a", &format!("{prefix}1.0.0"));
        commit(dir, 2, "feat: more", "a", "");
        succeeds(dir, &["changelog", "-w"]);
        let text = read(dir, "CHANGELOG.md");
        let expected = format!("{prefix}1.0.0...HEAD");
        assert_eq!(link(&text, "Unreleased"), Some(expected.as_str()));

        git(dir, 3, &["checkout", "--quiet", "--", "."]);
        std::fs::remove_file(dir.join("CHANGELOG.md")).unwrap();
        succeeds(dir, &["bump"]);
        let expected = format!("{prefix}1.0.0...{prefix}1.1.0");
        let text = read(dir, "CHANGELOG.md");
        assert_eq!(link(&text, "1.1.0"), Some(expected.as_str()), "{text}");
        // Both names are tags.
        for tag in expected.split("...") {
            git(
                dir,
                3,
                &["rev-parse", "--verify", &format!("refs/tags/{tag}")],
            );
        }
        let [full, _] = succeeds(dir, &["changelog", "--full"]);
        let target = format!("compare/{expected}\n");
        assert!(full.contains(&target), "{full}");
    }
}

#[test]
fn a_calver_bump_links_the_tags_with_the_configured_prefix() {
    let config = "scheme = \"calver\"\n[versioning]\ntag_prefix = \"app-\"\n";
    let repo = repository(&[(".git-std.toml", config), ("Cargo.toml", CARGO)]);
    let dir = repo.path();
    commit(dir, 1, "feat: start", "a", "app-2020.1.0");
    commit(dir, 2, "feat: more", "a", "");
    succeeds(dir, &["bump"]);
    let text = read(dir, "CHANGELOG.md");
    let (version, _) = &sections(&text)[0];
    let expected = format!("app-2020.1.0...app-{version}");
    assert_eq!(link(&text, version), Some(expected.as_str()), "{text}");
}

#[test]
fn a_monorepo_bump_links_the_tags_of_the_root_and_the_packages() {
    for template in ["{name}@{version}", "{name}/v{version}"] {
        let config = format!(
            "monorepo = true\n[versioning]\ntag_prefix = \"app-\"\ntag_template = \"{template}\"\n\
            [[packages]]\nname = \"core\"\npath = \"core\"\n"
        );
        let package = CARGO.replace("app", "core");
        let root = "[workspace]\nmembers = [\"core\"]\n";
        let repo = repository(&[
            (".git-std.toml", &config),
            ("Cargo.toml", root),
            ("core/Cargo.toml", &package),
        ]);
        let dir = repo.path();
        let tag = |version: &str| {
            template
                .replace("{name}", "core")
                .replace("{version}", version)
        };
        commit(dir, 1, "feat: start", "core/a", &tag("1.0.0"));
        git(dir, 1, &["tag", "app-0.1.0"]);
        commit(dir, 2, "fix: more", "core/a", "");
        succeeds(dir, &["changelog", "--package", "core", "-w"]);
        let text = read(dir, "core/CHANGELOG.md");
        let expected = format!("{}...HEAD", tag("1.0.0"));
        assert_eq!(link(&text, "Unreleased"), Some(expected.as_str()));

        std::fs::remove_file(dir.join("core/CHANGELOG.md")).unwrap();
        succeeds(dir, &["bump"]);
        let expected = format!("{}...{}", tag("1.0.0"), tag("1.0.1"));
        let text = read(dir, "core/CHANGELOG.md");
        assert_eq!(link(&text, "1.0.1"), Some(expected.as_str()), "{text}");
        let text = read(dir, "CHANGELOG.md");
        assert_eq!(
            link(&text, "0.1.1"),
            Some("app-0.1.0...app-0.1.1"),
            "{text}"
        );
    }
}
