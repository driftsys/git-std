//! `workspace.exclude` and `publish.workspace` have the meaning that Cargo gives them.

mod version_file_support;
use version_file_support::*;

const VENDORED: &str = "[package]\nname = \"vendored\"\nversion = \"1.0.0\"\n";
const A: &str = "[package]\nname = \"a\"\nversion = \"1.0.0\"\n";

fn workspace(members: &str, exclude: &str) -> String {
    format!("[workspace]\nmembers = [{members}]\nexclude = [{exclude}]\n")
}

/// Whether the bump with this plan changes `file`.
fn changes(plan: &[u8], file: &str) -> bool {
    let plan: serde_json::Value = serde_json::from_slice(plan).unwrap();
    let effects = plan["effects"].as_array().unwrap();
    effects.iter().any(|effect| effect["target"] == *file)
}

/// `exclude` has paths, not patterns. A literal path in `members` is stronger.
#[test]
fn an_excluded_crate_does_not_change() {
    for (members, exclude, is_excluded) in [
        ("\"crates/*\"", "\"crates/vendored\"", true),
        ("\"crates/*\"", "\"./crates/vendored/\"", true),
        ("\"crates/*\"", "\"crates/x/../vendored\"", false),
        ("\"crates/*\"", "\"crates/vend\"", false),
        ("\"crates/*\"", "\"crates/v*\"", false),
        (
            "\"crates/a\", \"crates/vendored\"",
            "\"crates/vendored\"",
            false,
        ),
        (
            "\"crates/*\", \"./crates/vendored\"",
            "\"crates/vendored\"",
            false,
        ),
        ("\"crates/a\", \"crates/[v]*\"", "\"crates/vendored\"", true),
        ("\"crates/a/../*\"", "\"crates/vendored\"", true),
        // Cargo compares the path of the manifest.
        ("\"crates/*\"", "\"crates/vendored/Cargo.toml\"", true),
        (
            "\"crates/*\", \"crates/vendored/Cargo.toml\"",
            "\"crates/vendored\"",
            false,
        ),
    ] {
        let repo = repository(&[
            ("Cargo.toml", &workspace(members, exclude)),
            ("crates/a/Cargo.toml", A),
            ("crates/vendored/Cargo.toml", VENDORED),
            ("crates/vendored/VERSION", "1.0.0\n"),
        ]);
        let plan = succeeds(repo.path(), &["bump", "--dry-run", "--format", "json"]);
        let has_plan = changes(&plan.stdout, "crates/vendored/Cargo.toml");
        assert_eq!(has_plan, !is_excluded, "{members} {exclude}");
        let observed = text(&plan.stdout).contains("crates/vendored/Cargo.toml");
        assert_eq!(observed, !is_excluded, "{members} {exclude}");
        succeeds(repo.path(), &["bump", "--no-tag"]);
        let version = if is_excluded { "1.0.0" } else { "1.1.0" };
        let manifest = released(repo.path(), "crates/vendored/Cargo.toml");
        assert!(
            manifest.contains(version),
            "{members} {exclude}: {manifest}"
        );
        let plain = released(repo.path(), "crates/vendored/VERSION");
        assert_eq!(plain, format!("{version}\n"), "{members} {exclude}");
        assert!(released(repo.path(), "crates/a/Cargo.toml").contains("1.1.0"));
        // The tag command refuses each path with `..`, and the path of a manifest.
        if !members.contains("..") && !members.contains("Cargo.toml") {
            succeeds(repo.path(), &["tag", "HEAD"]);
        }
    }
}

/// The crate can also be below the excluded path.
#[test]
fn a_crate_in_an_excluded_directory_does_not_change() {
    let repo = repository(&[
        (
            "Cargo.toml",
            &workspace("\"crates/**\"", "\"crates/other\""),
        ),
        ("crates/a/Cargo.toml", A),
        ("crates/other/vendored/Cargo.toml", VENDORED),
    ]);
    succeeds(repo.path(), &["bump"]);
    let manifest = released(repo.path(), "crates/other/vendored/Cargo.toml");
    assert_eq!(manifest, VENDORED);
}

/// Its dependency on a package does not change either.
#[test]
fn an_excluded_crate_is_not_a_package_of_a_monorepo() {
    let vendored =
        format!("{VENDORED}[dependencies]\na = {{ path = \"../a\", version = \"=1.0.0\" }}\n");
    let repo = repository(&[
        (".git-std.toml", "monorepo = true\n"),
        (
            "Cargo.toml",
            &workspace("\"crates/*\"", "\"crates/vendored\""),
        ),
        ("crates/a/Cargo.toml", A),
        ("crates/vendored/Cargo.toml", &vendored),
    ]);
    for name in ["a", "vendored"] {
        let file = repo.path().join("crates").join(name).join("change");
        std::fs::write(file, "new").unwrap();
    }
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "--quiet", "-m", "feat: change"]);
    succeeds(repo.path(), &["bump"]);
    succeeds(repo.path(), &["tag", "HEAD"]);
    let tags = git(repo.path(), &["tag", "--points-at", "HEAD"]);
    assert!(tags.contains("a@") && !tags.contains("vendored"), "{tags}");
    let manifest = released(repo.path(), "crates/vendored/Cargo.toml");
    assert_eq!(manifest, vendored);
}

/// The crate is private, so it keeps its own version.
#[test]
fn a_crate_can_inherit_that_it_is_private() {
    for (publish, version) in [("false", "0.3.0"), ("true", "1.1.0")] {
        let root = format!(
            "[workspace]\nmembers = [\"crates/*\"]\n[workspace.package]\npublish = {publish}\n"
        );
        let private = "[package]\nname = \"p\"\nversion = \"0.3.0\"\npublish.workspace = true\n";
        let repo = repository(&[
            ("Cargo.toml", &root),
            ("crates/a/Cargo.toml", A),
            ("crates/p/Cargo.toml", private),
            ("crates/p/VERSION", "0.3.0\n"),
        ]);
        let plan = succeeds(repo.path(), &["bump", "--dry-run", "--format", "json"]);
        let has_plan = changes(&plan.stdout, "crates/p/Cargo.toml");
        assert_eq!(has_plan, publish == "true");
        succeeds(repo.path(), &["bump", "--no-tag"]);
        let manifest = released(repo.path(), "crates/p/Cargo.toml");
        assert!(manifest.contains(version), "{publish}: {manifest}");
        let plain = released(repo.path(), "crates/p/VERSION");
        assert_eq!(plain, format!("{version}\n"));
        succeeds(repo.path(), &["tag", "HEAD"]);
    }
}

/// The bump does not have to read the manifest of a private crate.
#[test]
fn a_private_crate_can_have_a_comment_in_another_encoding() {
    let root = "[workspace]\nmembers = [\"crates/*\"]\n[workspace.package]\npublish = false\n\
        version = \"1.0.0\"\n";
    let repo = repository(&[("Cargo.toml", root), ("crates/p/VERSION", "0.3.0\n")]);
    let mut manifest = b"# \xff\n".to_vec();
    manifest.extend(b"[package]\nname = \"p\"\nversion = \"0.3.0\"\npublish.workspace = true\n");
    std::fs::write(repo.path().join("crates/p/Cargo.toml"), manifest).unwrap();
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "--quiet", "-m", "feat: add p"]);
    succeeds(repo.path(), &["bump"]);
    assert!(released(repo.path(), "Cargo.toml").contains("1.1.0"));
}

/// The literal path in `members` also includes the directories below it.
#[test]
fn a_crate_below_a_literal_member_is_not_excluded() {
    let members = "\"crates/a\", \"crates/a/*\"";
    let repo = repository(&[
        ("Cargo.toml", &workspace(members, "\"crates/a/sub\"")),
        ("crates/a/Cargo.toml", A),
        ("crates/a/sub/Cargo.toml", VENDORED),
    ]);
    succeeds(repo.path(), &["bump"]);
    let manifest = released(repo.path(), "crates/a/sub/Cargo.toml");
    assert!(manifest.contains("1.1.0"), "{manifest}");
}

/// Without a crate in `members`, the packages are the directories with a version file.
#[test]
fn an_excluded_directory_is_not_a_package() {
    for root in [
        "[package]\nname = \"r\"\nversion = \"1.0.0\"\n[workspace]\nexclude = [\"crates/vendored\", \"crates/node\"]\n",
        "[workspace]\nmembers = [\"crates/v*\"]\nexclude = [\"crates/vendored\"]\n",
    ] {
        let repo = repository(&[
            (".git-std.toml", "monorepo = true\n"),
            ("Cargo.toml", root),
            ("crates/vendored/Cargo.toml", VENDORED),
            (
                "crates/node/package.json",
                "{\"name\": \"node\", \"version\": \"1.0.0\"}\n",
            ),
        ]);
        for name in ["node", "vendored"] {
            std::fs::write(repo.path().join("crates").join(name).join("change"), "new").unwrap();
        }
        git(repo.path(), &["add", "."]);
        git(repo.path(), &["commit", "--quiet", "-m", "feat: change"]);
        succeeds(repo.path(), &["bump"]);
        let tags = git(repo.path(), &["tag", "--points-at", "HEAD"]);
        assert!(
            tags.contains("node@") && !tags.contains("vendored@"),
            "{tags}"
        );
    }
}

/// Two patterns in `members` can match one crate.
#[test]
fn a_crate_that_two_patterns_match_is_one_package() {
    let repo = repository(&[
        (".git-std.toml", "monorepo = true\n"),
        (
            "Cargo.toml",
            &workspace("\"crates/a\", \"./crates/a\", \"crates/*\"", ""),
        ),
        ("crates/a/Cargo.toml", A),
    ]);
    std::fs::write(repo.path().join("crates/a/change"), "new").unwrap();
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "--quiet", "-m", "feat: change"]);
    succeeds(repo.path(), &["bump"]);
    let tags = git(repo.path(), &["tag", "--points-at", "HEAD"]);
    assert_eq!(tags.matches("a@").count(), 1, "{tags}");
}

/// Commits still happen in an excluded crate.
#[test]
fn the_name_of_an_excluded_crate_is_a_scope() {
    let repo = repository(&[
        (".git-std.toml", "monorepo = true\n"),
        (
            "Cargo.toml",
            &workspace("\"crates/*\", \"tools/*\"", "\"tools/vendored\""),
        ),
        ("crates/a/Cargo.toml", A),
        ("tools/vendored/Cargo.toml", VENDORED),
    ]);
    succeeds(repo.path(), &["lint", "--strict", "fix(vendored): change"]);
}
