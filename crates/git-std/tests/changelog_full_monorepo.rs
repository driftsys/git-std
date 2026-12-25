//! `git std changelog --full` in a monorepo replaces only the root changelog.

use std::path::Path;

const RELEASED: &str = "# Changelog\n\n## 1.0.0 (2025-01-01)\n\n- by hand\n";

fn run(program: &mut std::process::Command, dir: &Path) {
    let output = program
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_STD_NO_UPDATE_CHECK", "1")
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(output.status.success(), "{program:?}: {output:?}");
}

/// A monorepo with the package `a` and one commit. Runs `git std changelog` with
/// `options` and returns the root changelog, if any, and the one of `a`.
fn changelogs(options: &[&str]) -> (Option<String>, String) {
    let repo = tempfile::tempdir().unwrap();
    let dir = repo.path();
    let config = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"a\"\n";
    std::fs::write(dir.join(".git-std.toml"), config).unwrap();
    std::fs::create_dir(dir.join("a")).unwrap();
    std::fs::write(dir.join("a/CHANGELOG.md"), RELEASED).unwrap();
    let identity = ["-c", "user.name=T", "-c", "user.email=t@example.com"];
    for args in [
        &["init", "-q"][..],
        &["add", "."],
        &["commit", "-q", "-m", "feat: start"],
    ] {
        let mut git = std::process::Command::new("git");
        run(git.args(identity).args(args), dir);
    }
    let binary = assert_cmd::Command::cargo_bin("git-std").unwrap();
    let mut git_std = std::process::Command::new(binary.get_program());
    run(git_std.arg("changelog").args(options), dir);
    let read = |path: &str| std::fs::read_to_string(dir.join(path));
    (read("CHANGELOG.md").ok(), read("a/CHANGELOG.md").unwrap())
}

#[test]
fn full_keeps_the_releases_of_a_package() {
    let (root, package) = changelogs(&["--full", "-w"]);
    assert!(root.unwrap().contains("- start"));
    assert!(
        package.contains("## 1.0.0 (2025-01-01)\n\n- by hand\n"),
        "{package}"
    );
    assert!(package.contains("- start"), "{package}");
}

#[test]
fn full_has_no_effect_with_a_package() {
    let (root, package) = changelogs(&["--package", "a", "--full", "-w"]);
    assert_eq!(root, None);
    assert!(package.contains("- by hand"), "{package}");
    assert!(package.contains("- start"), "{package}");
}
