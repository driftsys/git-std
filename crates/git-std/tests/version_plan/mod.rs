use std::path::Path;

use assert_cmd::Command;

/// Make Git ignore the configuration of the user and of the system.
const NO_USER_CONFIG: [(&str, &str); 2] = [
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
];

/// Run Git in the test repository.
pub(super) fn git(dir: &Path, args: &[&str]) {
    let output = std::process::Command::new("git")
        .current_dir(dir)
        .args(args)
        .envs(NO_USER_CONFIG)
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?} failed");
}

/// Create a project with one commit and no tags.
pub(super) fn repository(
    scheme: &str,
    monorepo: bool,
    version: Option<&str>,
    message: &str,
) -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    let dir = repo.path();
    git(dir, &["init", "--quiet", "--initial-branch=main"]);
    git(dir, &["config", "user.name", "Test"]);
    git(dir, &["config", "user.email", "test@test.com"]);
    let mut config = format!("scheme = \"{scheme}\"\n");
    let cargo = |path: &Path, value: &str| {
        std::fs::write(
            path.join("Cargo.toml"),
            format!("[package]\nname = \"demo\"\nversion = \"{value}\"\n"),
        )
        .unwrap();
    };
    if monorepo {
        config.push_str("monorepo = true\n[[packages]]\nname = \"core\"\npath = \"crates/core\"\n");
        let package = dir.join("crates/core");
        std::fs::create_dir_all(&package).unwrap();
        cargo(&package, if scheme == "semver" { "0.3.0" } else { "1.0.0" });
        if let Some(value) = version {
            std::fs::write(dir.join("VERSION"), value).unwrap();
        }
    } else if let Some(value) = version {
        cargo(dir, value);
    }
    std::fs::write(dir.join(".git-std.toml"), config).unwrap();
    git(dir, &["add", "."]);
    git(dir, &["commit", "-qm", message]);
    repo
}

/// Run git-std with isolated Git configuration.
pub(super) fn command(dir: &Path) -> Command {
    let mut command = Command::cargo_bin("git-std").unwrap();
    command.envs(NO_USER_CONFIG).current_dir(dir);
    command
}

/// Return the output of a successful query.
pub(super) fn stdout(dir: &Path, args: &[&str]) -> String {
    let result = command(dir).args(args).assert().success();
    if args[0] == "version" {
        assert!(result.get_output().stderr.is_empty());
    }
    String::from_utf8(result.get_output().stdout.clone()).unwrap()
}

/// Parse a successful JSON response.
pub(super) fn json(dir: &Path, args: &[&str]) -> serde_json::Value {
    serde_json::from_str(&stdout(dir, args)).unwrap()
}

/// Request a machine-readable release plan.
pub(super) const PLAN: &[&str] = &["bump", "--dry-run", "--format", "json"];
