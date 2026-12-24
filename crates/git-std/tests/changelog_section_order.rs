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

const CONFIGURED_TITLES: [&str; 6] = ["Speed", "Repairs", "Structure", "Texts", "News", "Undone"];

/// The packages in monorepo mode: with its own sections, without changelog
/// settings, and with only a title.
const PACKAGES: [&str; 3] = ["core", "plain", "titled"];

/// Make Git ignore the configuration of the user and of the system.
const NO_USER_CONFIG: [(&str, &str); 2] = [
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
];

fn git(dir: &Path, args: &[&str]) {
    let status = std::process::Command::new("git")
        .current_dir(dir)
        .args(args)
        .envs(NO_USER_CONFIG)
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
        .envs(NO_USER_CONFIG)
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
    git(path, &["init", "-q", "--initial-branch=main"]);
    for (key, value) in [("user.name", "Test"), ("user.email", "test@test.com")] {
        git(path, &["config", key, value]);
    }
    std::fs::write(path.join(".git-std.toml"), configuration).unwrap();
    std::fs::write(
        path.join("Cargo.toml"),
        "[package]\nname = \"one\"\nversion = \"1.0.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    for package in PACKAGES {
        std::fs::create_dir(path.join(package)).unwrap();
        let manifest =
            format!("[package]\nname = \"{package}\"\nversion = \"1.0.0\"\nedition = \"2021\"\n");
        std::fs::write(path.join(package).join("Cargo.toml"), manifest).unwrap();
    }
    git(path, &["add", "."]);
    git(path, &["commit", "-q", "-m", "chore: init"]);
    git(path, &["tag", "-a", "v1.0.0", "-m", "v1.0.0"]);
    for package in PACKAGES {
        let tag = format!("{package}@1.0.0");
        git(path, &["tag", "-a", &tag, "-m", &tag]);
    }
    for message in COMMITS {
        for package in PACKAGES {
            std::fs::write(path.join(package).join("change"), message).unwrap();
        }
        git(path, &["add", "."]);
        git(path, &["commit", "-q", "-m", message]);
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

    assert_eq!(section_titles(&changelog), CONFIGURED_TITLES);
}

#[test]
fn bump_accepts_its_own_plan_with_several_sections() {
    let repo = repository(CONFIGURED);
    let path = repo.path();
    let plan: serde_json::Value =
        serde_json::from_str(&git_std(path, &["bump", "--dry-run", "--format", "json"])).unwrap();
    let id = plan["plan_id"].as_str().unwrap();

    git_std(path, &["bump", "--expect-plan", id]);

    let changelog = std::fs::read_to_string(path.join("CHANGELOG.md")).unwrap();
    assert_eq!(section_titles(&changelog), CONFIGURED_TITLES);
}

fn monorepo_configuration() -> String {
    let packages = PACKAGES.map(|name| {
        let settings = match name {
            "core" => {
                "[packages.changelog.sections]\nrevert = \"R\"\ndocs = \"D\"\nfix = \"B\"\nfeat = \"F\"\n"
            }
            "titled" => "[packages.changelog]\ntitle = \"Own title\"\n",
            _ => "",
        };
        format!("[[packages]]\nname = \"{name}\"\npath = \"{name}\"\n{settings}")
    });
    format!("monorepo = true\n{CONFIGURED}{}", packages.concat())
}

/// Bump, and check the sections in all changelogs of the monorepo.
fn assert_monorepo_changelogs(path: &Path) {
    git_std(path, &["bump"]);

    let titles = |file: &str| {
        let changelog = std::fs::read_to_string(path.join(file)).unwrap();
        section_titles(&changelog)
            .into_iter()
            .map(str::to_string)
            .collect::<Vec<_>>()
    };
    assert_eq!(titles("core/CHANGELOG.md"), ["R", "D", "B", "F"]);
    for file in ["CHANGELOG.md", "plain/CHANGELOG.md", "titled/CHANGELOG.md"] {
        assert_eq!(titles(file), CONFIGURED_TITLES, "{file}");
    }
}

#[test]
fn monorepo_changelogs_have_the_order_of_their_sections() {
    let repo = repository(&monorepo_configuration());

    assert_monorepo_changelogs(repo.path());
}

#[test]
fn a_refresh_of_the_configuration_keeps_the_order_of_the_sections() {
    let repo = repository(&monorepo_configuration());
    let path = repo.path();

    git_std(path, &["init", "--refresh"]);

    let refreshed = std::fs::read_to_string(path.join(".git-std.toml")).unwrap();
    assert_ne!(refreshed, monorepo_configuration());
    git(path, &["add", "."]);
    git(path, &["commit", "-q", "-m", "chore: refresh"]);
    assert_monorepo_changelogs(path);
}
