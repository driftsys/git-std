//! What a bump reports when there is no release tag.

use super::monorepo_support::{
    BOTH, CARGO_B, CARGO_ROOT, bump, bump_output, cargo, git, repository,
};

const TAGS: [&str; 3] = ["v3.0.0", "a@1.0.0", "b@2.0.0"];

fn remove_tags(repo: &tempfile::TempDir, tags: &[&str]) {
    git(repo.path(), &[&["tag", "--delete"], tags].concat());
}

/// A single package at 3.0.0, or a monorepo with the packages `a` and `b`.
fn untagged(config: &str) -> tempfile::TempDir {
    let version = "[workspace.package]\nversion = \"3.0.0\"\n";
    let root = format!("{}\n{version}", CARGO_ROOT);
    let files = cargo(&[(".git-std.toml", config), ("Cargo.toml", &root)]);
    let repo = repository(&files, "feat: add", &BOTH);
    remove_tags(&repo, &TAGS);
    let url = "https://github.com/o/r.git";
    git(repo.path(), &["remote", "add", "origin", url]);
    repo
}

/// The version in the files is not a release.
#[test]
fn the_json_output_has_no_previous_version() {
    for config in ["", "scheme = \"patch\"\n", "monorepo = true\n"] {
        let repo = untagged(config);
        for args in [
            &["--dry-run", "--format", "json"][..],
            &["--format", "json"],
        ] {
            let output = bump_output(repo.path(), args);
            let text = String::from_utf8(output.stdout).unwrap();
            let json: serde_json::Value = serde_json::from_str(&text).unwrap();
            assert!(json["status"].is_string(), "{text}");
            assert!(!text.contains("previous_version"), "{config}: {text}");
        }
    }
}

/// A link to a comparison would need the tag of the previous release.
#[test]
fn the_changelogs_have_no_comparison() {
    let (single, monorepo) = (
        &["CHANGELOG.md"][..],
        &["CHANGELOG.md", "crates/a/CHANGELOG.md"],
    );
    for (config, args, changelogs) in [
        ("", &[][..], single),
        ("scheme = \"patch\"\n", &[], single),
        ("", &["--stable"], single),
        ("monorepo = true\n", &[], monorepo),
    ] {
        let repo = untagged(config);
        bump(repo.path(), args);
        for file in changelogs {
            let changelog = git(repo.path(), &["show", &format!("HEAD:{file}")]);
            assert!(changelog.contains("- add"), "{changelog}");
            assert!(!changelog.contains("/compare/"), "{config}: {changelog}");
        }
    }
}

#[test]
fn the_text_shows_the_versions_in_the_files() {
    let b = format!("{CARGO_B}\n[dependencies]\na = {{ workspace = true }}\n");
    let version = "[workspace.package]\nversion = \"3.0.0\"\n";
    let root = format!("{}\n{version}", CARGO_ROOT);
    let files = cargo(&[("Cargo.toml", &root), ("crates/b/Cargo.toml", &b)]);
    let repo = repository(&files, "feat: add", &BOTH[..1]);
    remove_tags(&repo, &TAGS);

    let text = bump(repo.path(), &["--dry-run"]);

    for line in ["Root: 3.0.0 \u{2192} 3.1.0", "a: 1.0.0 \u{2192} 1.1.0"] {
        assert!(text.contains(line), "{text}");
    }
    assert!(!text.contains("none \u{2192}"), "{text}");
}
