//! The versioning schemes on the branch that `git std bump --stable` creates.

use std::path::Path;

use assert_cmd::Command;

/// Make Git ignore the configuration of the user and of the system.
const NO_USER_CONFIG: [(&str, &str); 2] = [
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
];

fn git(dir: &Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .current_dir(dir)
        .args(args)
        .envs(NO_USER_CONFIG)
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?} failed");
    String::from_utf8(output.stdout).unwrap()
}

/// A repository at 1.0.0 with this `.git-std.toml` and the package `a`.
fn repository(config: Option<&str>) -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    let dir = repo.path();
    git(dir, &["init", "--quiet", "--initial-branch=main"]);
    git(dir, &["config", "user.name", "Test"]);
    git(dir, &["config", "user.email", "test@test.com"]);
    std::fs::create_dir(dir.join("a")).unwrap();
    std::fs::write(dir.join("a/file"), "").unwrap();
    if let Some(config) = config {
        std::fs::write(dir.join(".git-std.toml"), config).unwrap();
    }
    git(dir, &["add", "."]);
    git(dir, &["commit", "--quiet", "-m", "feat: add"]);
    git(dir, &["tag", "v1.0.0"]);
    repo
}

fn bump(dir: &Path, args: &[&str]) -> assert_cmd::assert::Assert {
    let mut command = Command::cargo_bin("git-std").unwrap();
    command
        .envs(NO_USER_CONFIG)
        .env_remove("GIT_STD_SKIP_HOOKS");
    command.arg("bump").args(args).current_dir(dir).assert()
}

/// Create a stable branch and check it out. Returns the repository and the
/// configuration on the branch.
fn stable_branch(config: Option<&str>) -> (tempfile::TempDir, String) {
    let repo = repository(config);
    let dir = repo.path();
    let file = dir.join(".git-std.toml");

    bump(dir, &["--stable"]).success();

    assert_eq!(git(dir, &["branch", "--show-current"]), "main\n");
    assert_eq!(git(dir, &["tag", "--points-at", "HEAD"]), "v2.0.0\n");
    assert_eq!(std::fs::read_to_string(&file).ok().as_deref(), config);
    git(dir, &["checkout", "--quiet", "stable-v1.0"]);
    let on_branch = std::fs::read_to_string(&file).unwrap();
    (repo, on_branch)
}

#[test]
fn a_new_feature_gives_a_patch_version() {
    let versioning = "[versioning]\ntag_prefix = \"v\"\n";
    for config in [None, Some(""), Some(versioning)] {
        let (repo, _) = stable_branch(config);
        let dir = repo.path();
        git(
            dir,
            &["commit", "--quiet", "--allow-empty", "-m", "feat: b"],
        );

        let output = bump(dir, &["--dry-run"])
            .success()
            .get_output()
            .stderr
            .clone();
        let output = String::from_utf8(output).unwrap();
        assert!(output.contains("(patch)"), "{config:?}: {output}");
    }
}

#[test]
fn a_global_scheme_is_replaced_in_its_place() {
    let (_repo, config) = stable_branch(Some("strict = true\nscheme = \"semver\"\n"));
    assert_eq!(config, "strict = true\nscheme = \"patch\"\n");
}

/// Older versions wrote `scheme` to `[versioning]` and never used it. A bump
/// stops for it, also the one that creates a stable branch.
#[test]
fn a_scheme_in_the_versioning_table_stops_the_bump() {
    let config = "[versioning]  # tags\nscheme = \"semver\"\ntag_prefix = \"v\"\n";
    let repo = repository(Some(config));
    let dir = repo.path();

    let output = bump(dir, &["--stable"]).code(2).get_output().stderr.clone();
    let output = String::from_utf8(output).unwrap();
    assert!(output.contains("versioning.scheme"), "{output}");
    assert!(
        output.contains("delete it, or set scheme at the top of the file"),
        "{output}"
    );
    assert!(!output.contains("move "), "{output}");
    assert_eq!(git(dir, &["branch", "--format=%(refname:short)"]), "main\n");
    assert_eq!(git(dir, &["tag"]), "v1.0.0\n");
    let on_disk = std::fs::read_to_string(dir.join(".git-std.toml")).unwrap();
    assert_eq!(on_disk, config);
}

/// The layout of the examples in the documentation.
#[test]
fn only_the_schemes_change() {
    let config = |global: &str, scheme: &str| {
        format!(
            "#:schema https://example.com/schema.json\n{global}# Release settings\n\n\
             [versioning]  # tags\ntag_prefix = \"v\"\n\n\
             [changelog.sections]\nscheme = \"semver\"\n\n\
             [[packages]]\nname = \"a\"\npath = \"a\"\n\
             scheme = {scheme}   # semver | calver | patch\n\n\
             [[packages]]\nscheme = \"calver\"  # override: date-based\n\
             name = \"b\"\npath = \"b\"\n"
        )
    };
    let (_repo, on_branch) = stable_branch(Some(&config("", "'semver'")));
    assert_eq!(on_branch, config("scheme = \"patch\"\n", "\"patch\""));
}

#[test]
fn the_scheme_of_a_package_is_replaced_except_calver() {
    for (scheme, on_branch) in [
        ("semver", "patch"),
        ("patch", "patch"),
        ("calver", "calver"),
    ] {
        for (start, end) in [
            ("[[packages]]\nname = \"a\"\npath = \"a\"\nscheme = ", "\n"),
            (
                "packages = [{ name = \"a\", path = \"a\", scheme = ",
                " }]\n",
            ),
            (
                "packages = [\n  {\n    scheme = ",
                ",\n    name = \"a\",\n    path = \"a\",\n  },\n]\n",
            ),
        ] {
            let config = |global: &str, scheme: &str| {
                format!("monorepo = true\n\"scheme\" = \"{global}\"\n\n{start}\"{scheme}\"{end}")
            };
            let (_repo, config_on_branch) = stable_branch(Some(&config("semver", scheme)));
            assert_eq!(config_on_branch, config("patch", on_branch));
        }
    }
}

/// Then the commit on the branch changes no file.
#[test]
fn a_project_can_have_the_patch_scheme_already() {
    let config = "scheme = \"patch\"\n";
    let (repo, on_branch) = stable_branch(Some(config));
    assert_eq!(on_branch, config);
    let subject = git(repo.path(), &["log", "-1", "--format=%s"]);
    assert_eq!(subject, "chore(release): stabilize v1.0\n");
}

#[test]
fn a_configuration_that_is_not_valid_stops_the_bump() {
    let repo = repository(Some("#:schema https://example.com\nscheme = semver\n"));
    let output = bump(repo.path(), &["--stable"])
        .code(2)
        .get_output()
        .stderr
        .clone();
    let output = String::from_utf8(output).unwrap();
    let (_, error) = output.split_once("invalid .git-std.toml: ").unwrap();
    assert!(error.contains("line 2"), "{output}");
    let branches = git(repo.path(), &["branch", "--format", "%(refname:short)"]);
    assert_eq!(branches, "main\n");
}
