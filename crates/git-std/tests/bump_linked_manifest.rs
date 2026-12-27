//! A manifest that is a symbolic link.
#![cfg(unix)]

mod monorepo_support;
mod version_file_support;

use monorepo_support::{
    BOTH, CARGO_A, CARGO_B, bump, bump_output, cargo, git, repository, versions,
};

const LINK: &str = "crates/a/Cargo.toml";
const TARGET: &str = "shared/a.toml";

/// The manifest of `a`, which is not released, with a dependency on `b`.
fn manifest_of_a(requirement: &str) -> String {
    format!(
        "{CARGO_A}publish = false\n\n[dependencies]\nb = {{ path = \"../b\", version = \"{requirement}\" }}\n"
    )
}

fn names_link_as_updated(output: &str) -> bool {
    let mut lines = output.lines();
    lines.any(|line| line.contains(LINK) && line.contains("dependencies updated"))
}

/// Bump with `args` in a workspace in which the manifest of `a` is a link to [`TARGET`].
/// `b` is at `current` and gets `next`.
fn assert_link_stays(config: &str, args: &[&str], current: &str, next: &str) {
    let content = manifest_of_a(current);
    let b = CARGO_B.replace("2.0.0", current);
    let files = cargo(&[
        (".git-std.toml", config),
        ("crates/b/Cargo.toml", &b),
        (TARGET, &content),
    ]);
    let files: Vec<_> = files
        .into_iter()
        .filter(|(name, _)| *name != LINK)
        .collect();
    let repo = repository(&files, "chore: change", &["readme"]);
    let path = repo.path();
    std::os::unix::fs::symlink("../../shared/a.toml", path.join(LINK)).unwrap();
    for name in BOTH {
        std::fs::write(path.join(name), "new\n").unwrap();
    }
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", "feat: change"]);
    let warning = format!("{LINK}: symbolic link");

    let planned = bump(path, &[args, &["--dry-run"]].concat());
    // A monorepo bump has no list of updated files in JSON.
    let json = [args, &["--dry-run", "--format", "json"]].concat();
    let json = String::from_utf8(bump_output(path, &json).stdout).unwrap();
    if config.is_empty() {
        let plan: serde_json::Value = serde_json::from_str(&json).unwrap();
        let updated = plan["updated_files"].to_string();
        assert!(updated.contains("crates/b/Cargo.toml"), "{updated}");
        assert!(!updated.contains(LINK), "{updated}");
    }
    let output = bump_output(path, args);
    let printed = String::from_utf8(output.stderr).unwrap();

    // The dry run of a monorepo bump names no dependencies.
    if config.is_empty() {
        assert!(planned.contains(&warning), "{planned}");
    }
    assert!(!names_link_as_updated(&planned), "{planned}");
    assert!(printed.contains(&warning), "{printed}");
    assert!(!names_link_as_updated(&printed), "{printed}");
    assert_eq!(git(path, &["show", &format!("HEAD:{TARGET}")]), content);
    assert_eq!(git(path, &["status", "--porcelain"]), "");
    let released = format!("version = \"{next}\"");
    assert!(versions(path, "crates/b/Cargo.toml").contains(&released));
    assert!(versions(path, "Cargo.lock").contains(&released));
}

#[test]
fn a_bump_does_not_write_through_a_linked_manifest() {
    assert_link_stays("", &[], "3.0.0", "3.1.0");
}

#[test]
fn a_monorepo_bump_does_not_write_through_a_linked_manifest() {
    assert_link_stays("monorepo = true\n", &["--package", "b"], "2.0.0", "2.1.0");
}

#[test]
fn a_linked_manifest_without_a_change_gives_no_warning() {
    let manifest = format!("{CARGO_A}publish = false\n");
    let files = cargo(&[(TARGET, &manifest)]);
    let files: Vec<_> = files
        .into_iter()
        .filter(|(name, _)| *name != LINK)
        .collect();
    let repo = repository(&files, "chore: change", &["readme"]);
    let path = repo.path();
    std::os::unix::fs::symlink("../../shared/a.toml", path.join(LINK)).unwrap();
    std::fs::write(path.join("crates/b/change"), "new\n").unwrap();
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", "feat: change"]);

    let printed = bump(path, &["--package", "b"]);

    assert!(printed.contains("b@2.1.0"), "{printed}");
    assert!(!printed.contains("symbolic link"), "{printed}");
}

#[test]
fn a_linked_manifest_with_an_empty_version_stops_the_bump() {
    for (name, content) in [
        ("package.json", "{\"version\": \"\"}\n"),
        ("pyproject.toml", "[project]\nversion = \"\"\n"),
        ("project.toml", "version = \"\"\n"),
    ] {
        let target = format!("shared/{name}");
        let repo = version_file_support::repository(&[(&target, content)]);
        let path = repo.path();
        std::os::unix::fs::symlink(&target, path.join(name)).unwrap();
        git(path, &["add", "."]);
        git(path, &["commit", "--quiet", "-m", "chore: link"]);

        let message = format!("cannot update {name}: symbolic link");
        version_file_support::assert_stops_with(path, name, "GITSTD-IO-WRITE", &message);
    }
}
