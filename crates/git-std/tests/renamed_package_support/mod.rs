//! Monorepos in which packages do not have the name of their directory, for the tests of
//! `git std bump`.

use std::path::Path;

use super::version_file_support::*;

pub const MONOREPO: &str = "monorepo = true\n";
pub const LIST: &str = r#"["packages/*"]"#;
pub const TWO_LISTS: &str = r#"["packages/*", "apps/*", "libs/*"]"#;

pub fn manifest(name: &str, version: &str) -> String {
    format!("{{\"name\": \"{name}\", \"version\": \"{version}\"}}")
}

/// An npm workspace with a first commit, and `tags` on this commit.
pub fn npm(
    config: &str,
    entries: &str,
    files: &[(&str, &str)],
    tags: &[&str],
) -> tempfile::TempDir {
    let root = format!("{{\"workspaces\": {entries}}}");
    let mut all = vec![(".git-std.toml", config), ("package.json", &root)];
    all.extend(files);
    let repo = repository(&all);
    for tag in tags {
        git(repo.path(), &["tag", tag, "v1.0.0"]);
    }
    repo
}

/// `@s/web` 1.4.2 in `packages/web` and `@s/api` 2.0.0 in `packages/api`. Then one commit in
/// `packages/web`.
pub fn workspace(config: &str, entries: &str, tags: &[&str]) -> tempfile::TempDir {
    let web = manifest("@s/web", "1.4.2");
    let api = manifest("@s/api", "2.0.0");
    let files = [
        ("packages/web/package.json", &*web),
        ("packages/api/package.json", &*api),
    ];
    let repo = npm(config, entries, &files, tags);
    commit(repo.path(), "packages/web/new", "fix(web): change");
    repo
}

/// Two directories with the name `web`.
pub fn two_directories(web: (&str, &str), site: &str, tags: &[&str]) -> tempfile::TempDir {
    let web = manifest(web.0, web.1);
    let site = manifest("@s/site", site);
    let files = [
        ("packages/web/package.json", &*web),
        ("apps/web/package.json", &*site),
    ];
    npm(MONOREPO, TWO_LISTS, &files, tags)
}

pub fn commit(repo: &Path, file: &str, message: &str) {
    commit_text(repo, file, message, message);
}

pub fn commit_text(repo: &Path, file: &str, content: &str, message: &str) {
    let file = repo.join(file);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, content).unwrap();
    git(repo, &["add", "."]);
    git(repo, &["commit", "--quiet", "-m", message]);
}

/// The new version and the number of commits of each planned package.
pub fn planned(repo: &Path) -> Vec<String> {
    let output = succeeds(repo, &["bump", "--dry-run", "--format", "json"]);
    let plan: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let packages = plan["packages"].as_array().unwrap().iter();
    let field = |package: &serde_json::Value, key: &str| package[key].as_str().unwrap().to_string();
    let mut planned: Vec<_> = packages
        .map(|package| {
            let name = field(package, "name");
            let version = field(package, "new_version");
            format!("{name} {version} ({})", package["commit_count"])
        })
        .collect();
    planned.sort();
    planned
}

/// The bump names exactly `packages`, prints a command for each pair of a new and an old tag
/// in `commands`, and changes nothing.
pub fn assert_stops(repo: &Path, packages: &str, commands: &[(&str, &str)]) {
    let state = || git(repo, &["for-each-ref"]) + &git(repo, &["status", "--porcelain"]);
    let before = state();
    // `--yes`: the bump can be on another branch than `main`.
    let output = std_command(repo, &["bump", "--yes"]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert_eq!(state(), before);
    let error = text(&output.stderr);
    assert!(error.contains(&format!("in it: {packages}. ")), "{error}");
    let commands: Vec<_> = commands
        .iter()
        .map(|(new, old)| {
            let id = git(repo, &["rev-parse", &format!("{old}^{{commit}}")]);
            format!("git tag {new} {}", id.trim())
        })
        .collect();
    assert_eq!(printed_commands(&error), commands, "{error}");
}

pub fn printed_commands(error: &str) -> Vec<&str> {
    let lines = error.lines().map(str::trim);
    lines.filter(|line| line.starts_with("git tag ")).collect()
}
