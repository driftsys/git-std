//! The order of the sections in a generated changelog.

use std::path::Path;

/// Commits whose types are in the reverse of the default section order.
const COMMITS: [&str; 6] = [
    "docs: describe",
    "refactor: move",
    "revert: undo",
    "perf: cache",
    "fix: repair",
    "feat: add",
];

/// Section order that is neither the default nor the alphabetical one.
const CONFIGURED: &str = "[changelog.sections]\nperf = \"Speed\"\nfix = \"Repairs\"\n\
    refactor = \"Structure\"\ndocs = \"Texts\"\nfeat = \"News\"\nrevert = \"Undone\"\n";

fn git(dir: &Path, args: &[&str]) {
    let status = std::process::Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
        .status;
    assert!(status.success(), "git {args:?} failed");
}

/// Run `git std` and return its standard output.
fn git_std(dir: &Path, args: &[&str]) -> String {
    let output = assert_cmd::Command::cargo_bin("git-std")
        .unwrap()
        .current_dir(dir)
        .env("GIT_STD_NO_UPDATE_CHECK", "1")
        .args(args)
        .assert()
        .success();
    String::from_utf8(output.get_output().stdout.clone()).unwrap()
}

/// A repository with release 1.0.0, followed by [`COMMITS`].
fn repository(configuration: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    git(path, &["init", "-q"]);
    for (key, value) in [
        ("user.name", "Test"),
        ("user.email", "test@test.com"),
        ("commit.gpgsign", "false"),
        ("tag.gpgsign", "false"),
        ("core.hooksPath", "/dev/null"),
    ] {
        git(path, &["config", key, value]);
    }
    std::fs::write(path.join(".git-std.toml"), configuration).unwrap();
    std::fs::write(
        path.join("Cargo.toml"),
        "[package]\nname = \"one\"\nversion = \"1.0.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    git(path, &["add", "."]);
    git(path, &["commit", "-q", "-m", "chore: init"]);
    git(path, &["tag", "-a", "v1.0.0", "-m", "v1.0.0"]);
    for message in COMMITS {
        git(path, &["commit", "-q", "--allow-empty", "-m", message]);
    }
    dir
}

fn section_titles(changelog: &str) -> Vec<&str> {
    changelog
        .lines()
        .filter_map(|line| line.strip_prefix("### "))
        .collect()
}

#[test]
fn default_sections_have_the_documented_order() {
    let repo = repository("");

    let changelog = git_std(repo.path(), &["changelog"]);

    assert_eq!(
        section_titles(&changelog),
        [
            "Features",
            "Bug Fixes",
            "Performance",
            "Reverts",
            "Refactoring",
            "Documentation"
        ]
    );
}

#[test]
fn configured_sections_have_the_order_of_the_configuration_file() {
    let repo = repository(CONFIGURED);

    let changelog = git_std(repo.path(), &["changelog"]);

    assert_eq!(
        section_titles(&changelog),
        ["Speed", "Repairs", "Structure", "Texts", "News", "Undone"]
    );
}

#[test]
fn bump_accepts_its_own_plan_with_several_sections() {
    let repo = repository("");
    let path = repo.path();
    let plan: serde_json::Value =
        serde_json::from_str(&git_std(path, &["bump", "--dry-run", "--format", "json"])).unwrap();
    let id = plan["plan_id"].as_str().unwrap();

    git_std(path, &["bump", "--expect-plan", id]);

    let changelog = std::fs::read_to_string(path.join("CHANGELOG.md")).unwrap();
    assert_eq!(section_titles(&changelog).len(), COMMITS.len());
}
