#[path = "../support/mod.rs"]
mod support;

use snapbox::cmd::Command;
use snapbox::file;
use support::TestRepo;

/// Bump dry-run shows the version transition plan without writing.
#[test]
fn bump_dry_run_shows_plan() {
    let mut repo = TestRepo::new().with_cargo_toml("0.0.0");
    repo.git(&["add", "."]);
    repo.add_commit("chore: init");
    repo.create_tag("v0.1.0");
    repo.add_commit("feat: add feature A");

    Command::new(TestRepo::bin_path())
        .args(["bump", "--dry-run"])
        .current_dir(repo.path())
        .assert()
        .success()
        .stderr_eq(file![
            "../snapshots/bump/dry_run_shows_plan.stderr.expected"
        ]);
}

/// Bump with no bump-worthy commits reports that and exits 0.
#[test]
fn bump_no_bump_worthy_commits() {
    let mut repo = TestRepo::new().with_cargo_toml("0.0.0");
    repo.git(&["add", "."]);
    repo.add_commit("chore: init");
    repo.create_tag("v1.0.0");
    repo.add_commit("chore: update deps");

    Command::new(TestRepo::bin_path())
        .args(["bump"])
        .current_dir(repo.path())
        .assert()
        .success()
        .stderr_eq(file![
            "../snapshots/bump/no_bump_worthy_commits.stderr.expected"
        ]);
}

/// Bump with a breaking change produces a major version bump.
#[test]
fn bump_breaking_change_major() {
    let mut repo = TestRepo::new().with_cargo_toml("0.0.0");
    repo.git(&["add", "."]);
    repo.add_commit("chore: init");
    repo.create_tag("v1.2.3");
    repo.add_commit("feat!: remove old API");

    Command::new(TestRepo::bin_path())
        .args(["bump", "--dry-run"])
        .current_dir(repo.path())
        .assert()
        .success()
        .stderr_eq(file![
            "../snapshots/bump/breaking_change_major.stderr.expected"
        ]);
}

/// First release uses current version without bumping.
#[test]
fn bump_first_release() {
    let mut repo = TestRepo::new().with_cargo_toml("0.0.0");
    repo.git(&["add", "."]);
    repo.add_commit("feat: initial feature");

    Command::new(TestRepo::bin_path())
        .args(["bump", "--first-release"])
        .current_dir(repo.path())
        .assert()
        .success();

    // CHANGELOG.md should be created.
    assert!(repo.path().join("CHANGELOG.md").exists());

    // Version should stay at 0.0.0 (first-release doesn't bump).
    let cargo = std::fs::read_to_string(repo.path().join("Cargo.toml")).unwrap();
    assert!(cargo.contains("version = \"0.0.0\""));
}

/// `--release-as` forces a specific version, skipping calculation.
#[test]
fn bump_release_as_forced_version() {
    let mut repo = TestRepo::new().with_cargo_toml("0.0.0");
    repo.git(&["add", "."]);
    repo.add_commit("chore: init");
    repo.create_tag("v1.0.0");
    repo.add_commit("fix: patch something");

    Command::new(TestRepo::bin_path())
        .args(["bump", "--release-as", "3.0.0", "--dry-run"])
        .current_dir(repo.path())
        .assert()
        .success()
        .stderr_eq(file![
            "../snapshots/bump/release_as_forced_version.stderr.expected"
        ]);
}

/// `--prerelease rc` produces pre-release versions that increment.
#[test]
fn bump_prerelease_cycle() {
    let mut repo = TestRepo::new().with_cargo_toml("0.0.0");
    repo.git(&["add", "."]);
    repo.add_commit("chore: init");
    repo.create_tag("v1.0.0");
    repo.add_commit("feat: new feature");

    // First pre-release: 1.0.0 → 2.0.0-rc.0
    Command::new(TestRepo::bin_path())
        .args(["bump", "--prerelease", "rc", "--dry-run"])
        .current_dir(repo.path())
        .assert()
        .success()
        .stderr_eq(file![
            "../snapshots/bump/prerelease_cycle_first.stderr.expected"
        ]);

    // Run the actual bump to create the rc.0 tag.
    Command::new(TestRepo::bin_path())
        .args(["bump", "--prerelease", "rc", "--skip-changelog"])
        .current_dir(repo.path())
        .assert()
        .success();

    // Second pre-release with another commit: 2.0.0-rc.0 → 2.0.0-rc.1
    repo.add_commit("feat: another feature");

    Command::new(TestRepo::bin_path())
        .args(["bump", "--prerelease", "rc", "--dry-run"])
        .current_dir(repo.path())
        .assert()
        .success()
        .stderr_eq(file![
            "../snapshots/bump/prerelease_cycle_second.stderr.expected"
        ]);
}

/// `--no-tag` creates a commit but skips tag creation.
#[test]
fn bump_no_tag_flag() {
    let mut repo = TestRepo::new().with_cargo_toml("0.0.0");
    repo.git(&["add", "."]);
    repo.add_commit("chore: init");
    repo.create_tag("v1.0.0");
    repo.add_commit("feat: new feature");

    Command::new(TestRepo::bin_path())
        .args(["bump", "--no-tag", "--skip-changelog"])
        .current_dir(repo.path())
        .assert()
        .success();

    // Version file should be updated.
    let cargo = std::fs::read_to_string(repo.path().join("Cargo.toml")).unwrap();
    assert!(
        cargo.contains("version = \"1.1.0\""),
        "expected version 1.1.0, got: {cargo}"
    );

    // Tag should NOT exist.
    let output = std::process::Command::new("git")
        .current_dir(repo.path())
        .args(["tag", "-l"])
        .output()
        .unwrap();
    let tags = String::from_utf8_lossy(&output.stdout);
    assert!(
        !tags.contains("v1.1.0"),
        "tag v1.1.0 should not exist, found tags: {tags}"
    );
}

/// `--no-commit` updates files but skips commit and tag.
#[test]
fn bump_no_commit_flag() {
    let mut repo = TestRepo::new().with_cargo_toml("0.0.0");
    repo.git(&["add", "."]);
    repo.add_commit("chore: init");
    repo.create_tag("v1.0.0");
    repo.add_commit("feat: new feature");

    Command::new(TestRepo::bin_path())
        .args(["bump", "--no-commit", "--skip-changelog"])
        .current_dir(repo.path())
        .assert()
        .success();

    // Version file should be updated.
    let cargo = std::fs::read_to_string(repo.path().join("Cargo.toml")).unwrap();
    assert!(
        cargo.contains("version = \"1.1.0\""),
        "expected version 1.1.0, got: {cargo}"
    );

    // No new commit should have been created — HEAD message should still
    // be the feat commit, not a release commit.
    let msg_output = std::process::Command::new("git")
        .current_dir(repo.path())
        .args(["log", "-1", "--format=%s"])
        .output()
        .unwrap();
    let msg = String::from_utf8_lossy(&msg_output.stdout);
    assert!(
        !msg.contains("chore(release)"),
        "expected no release commit, got: {msg}"
    );

    // Tag should NOT exist.
    let output = std::process::Command::new("git")
        .current_dir(repo.path())
        .args(["tag", "-l"])
        .output()
        .unwrap();
    let tags = String::from_utf8_lossy(&output.stdout);
    assert!(
        !tags.contains("v1.1.0"),
        "tag v1.1.0 should not exist, found tags: {tags}"
    );
}

/// Dry-run detects both `Cargo.toml` and `package.json` version files.
#[test]
fn bump_multi_ecosystem() {
    let mut repo = TestRepo::new()
        .with_cargo_toml("1.0.0")
        .with_package_json("1.0.0");
    repo.git(&["add", "."]);
    repo.add_commit("chore: init");
    repo.create_tag("v1.0.0");
    repo.add_commit("feat: cross-platform feature");

    Command::new(TestRepo::bin_path())
        .args(["bump", "--dry-run"])
        .current_dir(repo.path())
        .assert()
        .success()
        .stderr_eq(file!["../snapshots/bump/multi_ecosystem.stderr.expected"]);
}

/// Dry-run with custom `[[version_files]]` shows the custom file in the plan.
#[test]
fn bump_dry_run_custom_version_file() {
    let mut repo = TestRepo::new().with_cargo_toml("1.0.0").with_config(
        r#"
[[version_files]]
path = "version.txt"
regex = 'version = "(\d+\.\d+\.\d+)"'
"#,
    );

    // Create the custom version file.
    std::fs::write(repo.path().join("version.txt"), "version = \"1.0.0\"\n").unwrap();

    repo.git(&["add", "."]);
    repo.add_commit("chore: init");
    repo.create_tag("v1.0.0");
    repo.add_commit("feat: add feature");

    Command::new(TestRepo::bin_path())
        .args(["bump", "--dry-run"])
        .current_dir(repo.path())
        .assert()
        .success()
        .stderr_eq(file![
            "../snapshots/bump/dry_run_custom_version_file.stderr.expected"
        ]);
}

/// Dry-run with a glob `[[version_files]]` path shows every matched file.
#[test]
fn bump_dry_run_glob_version_files() {
    let mut repo = TestRepo::new().with_cargo_toml("1.0.0").with_config(
        r#"
[[version_files]]
path = "skills/*/SKILL.md"
regex = 'version:\s*(\S+)'
"#,
    );

    std::fs::create_dir_all(repo.path().join("skills/alpha")).unwrap();
    std::fs::create_dir_all(repo.path().join("skills/beta")).unwrap();
    std::fs::write(
        repo.path().join("skills/alpha/SKILL.md"),
        "version: 1.0.0\n",
    )
    .unwrap();
    std::fs::write(repo.path().join("skills/beta/SKILL.md"), "version: 1.0.0\n").unwrap();

    repo.git(&["add", "."]);
    repo.add_commit("chore: init");
    repo.create_tag("v1.0.0");
    repo.add_commit("feat: add feature");

    Command::new(TestRepo::bin_path())
        .args(["bump", "--dry-run"])
        .current_dir(repo.path())
        .assert()
        .success()
        .stderr_eq(file![
            "../snapshots/bump/dry_run_glob_version_files.stderr.expected"
        ]);
}

/// Calver scheme produces a date-based version (YYYY.MM.PATCH).
#[test]
fn bump_calver_scheme() {
    let mut repo = TestRepo::new()
        .with_cargo_toml("0.0.0")
        .with_config("scheme = \"calver\"\n");
    repo.git(&["add", "."]);
    repo.add_commit("feat: initial feature");

    Command::new(TestRepo::bin_path())
        .args(["bump", "--dry-run"])
        .current_dir(repo.path())
        .assert()
        .success()
        .stderr_eq(file!["../snapshots/bump/calver_scheme.stderr.expected"]);
}

/// `--skip-changelog` dry-run omits the CHANGELOG.md line from the plan.
#[test]
fn bump_skip_changelog_dry_run() {
    let mut repo = TestRepo::new().with_cargo_toml("1.0.0");
    repo.git(&["add", "."]);
    repo.add_commit("chore: init");
    repo.create_tag("v1.0.0");
    repo.add_commit("feat: new feature");

    Command::new(TestRepo::bin_path())
        .args(["bump", "--skip-changelog", "--dry-run"])
        .current_dir(repo.path())
        .assert()
        .success()
        .stderr_eq(file![
            "../snapshots/bump/skip_changelog_dry_run.stderr.expected"
        ]);
}

/// Patch scheme bumps patch for a feat commit.
#[test]
fn bump_patch_scheme_dry_run() {
    let mut repo = TestRepo::new()
        .with_cargo_toml("0.0.0")
        .with_config("scheme = \"patch\"\n");
    repo.git(&["add", "."]);
    repo.add_commit("chore: init");
    repo.create_tag("v1.0.0");
    repo.add_commit("feat: new feature");

    Command::new(TestRepo::bin_path())
        .args(["bump", "--dry-run"])
        .current_dir(repo.path())
        .assert()
        .success()
        .stderr_eq(file![
            "../snapshots/bump/patch_scheme_dry_run.stderr.expected"
        ]);
}

/// `--stable --dry-run` shows the stable branch creation plan.
#[test]
fn bump_stable_dry_run() {
    let mut repo = TestRepo::new().with_cargo_toml("0.0.0");
    // Stage Cargo.toml so the working tree is clean (--stable requires it).
    std::process::Command::new("git")
        .current_dir(repo.path())
        .args(["add", "Cargo.toml"])
        .status()
        .unwrap();
    repo.git(&["add", "."]);
    repo.add_commit("chore: init");
    repo.create_tag("v1.2.0");
    repo.add_commit("feat!: breaking change");

    Command::new(TestRepo::bin_path())
        .args(["bump", "--stable", "--dry-run"])
        .current_dir(repo.path())
        .assert()
        .success()
        .stderr_eq(file!["../snapshots/bump/stable_dry_run.stderr.expected"]);
}

/// `--skip-changelog` actually skips writing CHANGELOG.md.
#[test]
fn bump_skip_changelog_no_file() {
    let mut repo = TestRepo::new().with_cargo_toml("1.0.0");
    repo.git(&["add", "."]);
    repo.add_commit("chore: init");
    repo.create_tag("v1.0.0");
    repo.add_commit("feat: new feature");

    Command::new(TestRepo::bin_path())
        .args(["bump", "--skip-changelog"])
        .current_dir(repo.path())
        .assert()
        .success();

    assert!(
        !repo.path().join("CHANGELOG.md").exists(),
        "CHANGELOG.md should not be created when --skip-changelog is used"
    );
}

/// `--push --dry-run` prints "Would push to origin" without actually pushing.
#[test]
fn bump_push_dry_run_shows_would_push() {
    let mut repo = TestRepo::new().with_cargo_toml("1.0.0");
    repo.git(&["add", "."]);
    repo.add_commit("chore: init");
    repo.create_tag("v1.0.0");
    repo.add_commit("feat: add feature");

    let output = std::process::Command::new(TestRepo::bin_path())
        .args(["bump", "--push", "--dry-run"])
        .current_dir(repo.path())
        .output()
        .expect("failed to run");
    assert!(output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("Would push to origin"),
        "stderr was: {stderr}"
    );
}

/// `--push upstream --dry-run` prints "Would push to upstream".
#[test]
fn bump_push_dry_run_named_remote() {
    let mut repo = TestRepo::new().with_cargo_toml("1.0.0");
    repo.git(&["add", "."]);
    repo.add_commit("chore: init");
    repo.create_tag("v1.0.0");
    repo.add_commit("feat: add feature");

    let output = std::process::Command::new(TestRepo::bin_path())
        .args(["bump", "--push", "upstream", "--dry-run"])
        .current_dir(repo.path())
        .output()
        .expect("failed to run");
    assert!(output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("Would push to upstream"),
        "stderr was: {stderr}"
    );
}

/// `--push` actually pushes commits and tags to a local bare remote.
#[test]
fn bump_push_to_local_remote() {
    let mut repo = TestRepo::new().with_cargo_toml("1.0.0");
    repo.git(&["add", "."]);
    repo.add_commit("chore: init");
    repo.create_tag("v1.0.0");
    repo.add_commit("feat: add feature");

    let remote_dir = tempfile::tempdir().expect("failed to create remote dir");
    std::process::Command::new("git")
        .args(["init", "--bare"])
        .current_dir(remote_dir.path())
        .status()
        .expect("git init --bare failed");

    std::process::Command::new("git")
        .args([
            "remote",
            "add",
            "origin",
            remote_dir.path().to_str().unwrap(),
        ])
        .current_dir(repo.path())
        .status()
        .expect("git remote add failed");

    Command::new(TestRepo::bin_path())
        .args(["bump", "--push", "--skip-changelog"])
        .current_dir(repo.path())
        .assert()
        .success();

    // Use `--git-dir` explicitly rather than `current_dir()` — modern git
    // refuses to operate against a bare repository via cwd alone when
    // `safe.bareRepository = explicit` is set (a hardening setting some
    // environments enable globally).
    let tag_output = std::process::Command::new("git")
        .args([
            "--git-dir",
            remote_dir.path().to_str().unwrap(),
            "tag",
            "-l",
        ])
        .output()
        .expect("git tag -l failed");
    let tags = String::from_utf8_lossy(&tag_output.stdout);
    assert!(
        tags.contains("v1.1.0"),
        "expected tag v1.1.0 in remote, found: {tags}"
    );
}

/// `project.toml` version field is updated during bump.
#[test]
fn bump_project_toml() {
    let mut repo = TestRepo::new().with_project_toml("1.0.0");
    repo.git(&["add", "."]);
    repo.add_commit("chore: init");
    repo.create_tag("v1.0.0");
    repo.add_commit("feat: new feature");

    Command::new(TestRepo::bin_path())
        .args(["bump", "--skip-changelog"])
        .current_dir(repo.path())
        .assert()
        .success();

    let content = std::fs::read_to_string(repo.path().join("project.toml")).unwrap();
    assert!(
        content.contains("version = \"1.1.0\""),
        "expected version 1.1.0 in project.toml, got: {content}"
    );
}

/// `project.json` version field is updated during bump.
#[test]
fn bump_project_json() {
    let mut repo = TestRepo::new().with_project_json("1.0.0");
    repo.git(&["add", "."]);
    repo.add_commit("chore: init");
    repo.create_tag("v1.0.0");
    repo.add_commit("feat: new feature");

    Command::new(TestRepo::bin_path())
        .args(["bump", "--skip-changelog"])
        .current_dir(repo.path())
        .assert()
        .success();

    let content = std::fs::read_to_string(repo.path().join("project.json")).unwrap();
    assert!(
        content.contains("\"version\": \"1.1.0\""),
        "expected version 1.1.0 in project.json, got: {content}"
    );
}

/// `project.yaml` version field is updated during bump.
#[test]
fn bump_project_yaml() {
    let mut repo = TestRepo::new().with_project_yaml("1.0.0");
    repo.git(&["add", "."]);
    repo.add_commit("chore: init");
    repo.create_tag("v1.0.0");
    repo.add_commit("feat: new feature");

    Command::new(TestRepo::bin_path())
        .args(["bump", "--skip-changelog"])
        .current_dir(repo.path())
        .assert()
        .success();

    let content = std::fs::read_to_string(repo.path().join("project.yaml")).unwrap();
    assert!(
        content.contains("version: \"1.1.0\""),
        "expected version 1.1.0 in project.yaml, got: {content}"
    );
}

/// `--dry-run` lists `project.toml` under "Would update:".
#[test]
fn bump_project_toml_dry_run() {
    let mut repo = TestRepo::new().with_project_toml("1.0.0");
    repo.git(&["add", "."]);
    repo.add_commit("chore: init");
    repo.create_tag("v1.0.0");
    repo.add_commit("feat: new feature");

    let output = std::process::Command::new(TestRepo::bin_path())
        .args(["bump", "--dry-run"])
        .current_dir(repo.path())
        .output()
        .expect("failed to run");
    assert!(output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("project.toml"),
        "expected project.toml in dry-run output, stderr was: {stderr}"
    );
}

/// `--push` with a nonexistent remote exits non-zero.
#[test]
fn bump_push_failure_exits_nonzero() {
    let mut repo = TestRepo::new().with_cargo_toml("1.0.0");
    repo.git(&["add", "."]);
    repo.add_commit("chore: init");
    repo.create_tag("v1.0.0");
    repo.add_commit("feat: add feature");

    Command::new(TestRepo::bin_path())
        .args(["bump", "--push", "nonexistent-remote", "--skip-changelog"])
        .current_dir(repo.path())
        .assert()
        .failure();
}

/// A forced release whose commits are all hidden still writes a changelog
/// section with the maintenance note, and commits it.
#[test]
fn bump_forced_with_only_hidden_commits_writes_maintenance_section() {
    let mut repo = TestRepo::new().with_cargo_toml("1.0.0");
    repo.git(&["add", "."]);
    repo.add_commit("chore: init");
    repo.create_tag("v1.0.0");
    repo.add_commit("chore(deps): update things");

    Command::new(TestRepo::bin_path())
        .args(["bump", "--release-as", "patch"])
        .current_dir(repo.path())
        .assert()
        .success();

    let changelog = repo.read("CHANGELOG.md");
    assert!(changelog.contains("## 1.0.1"), "got: {changelog}");
    assert!(
        changelog.contains("Maintenance release with no user-facing changes."),
        "got: {changelog}"
    );
    let stat = repo.git(&["show", "HEAD", "--stat"]);
    assert!(stat.contains("CHANGELOG.md"), "got: {stat}");
}

/// The dry run plans the maintenance changelog section.
#[test]
fn bump_forced_with_only_hidden_commits_dry_run_plans_changelog() {
    let mut repo = TestRepo::new().with_cargo_toml("1.0.0");
    repo.git(&["add", "."]);
    repo.add_commit("chore: init");
    repo.create_tag("v1.0.0");
    repo.add_commit("chore(deps): update things");

    let output = Command::new(TestRepo::bin_path())
        .args(["bump", "--release-as", "patch", "--dry-run"])
        .current_dir(repo.path())
        .assert()
        .success()
        .get_output()
        .stderr
        .clone();
    let stderr = String::from_utf8_lossy(&output);
    assert!(
        stderr.contains("Would update: CHANGELOG.md"),
        "got: {stderr}"
    );
}
