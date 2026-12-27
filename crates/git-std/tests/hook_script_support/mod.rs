//! Repositories with hook files, some of which git-std did not write. The test file also
//! needs the module `init_support`.
#![allow(dead_code)] // Each test file uses only a part.

use std::path::Path;

use crate::init_support::{git, isolated, repository, write};

pub const SCRIPT: &str = "#!/bin/sh\n./scripts/lint.sh\n";

/// The shim that git-std writes for `hook`.
pub fn shim(hook: &str) -> String {
    format!(
        "#!/bin/bash\n\
         # Managed by git-std \u{2014} do not edit.\n\
         # Configure commands in .githooks/{hook}.hooks\n\
         exec git std hook run {hook} -- \"$@\"\n"
    )
}

/// The shim of v0.4.0. This version of git-std has no command `hooks`.
pub fn outdated_shim(hook: &str) -> String {
    shim(hook).replace("git std hook run", "git std hooks run")
}

/// Run `git std`. Returns the exit code, stdout and stderr.
pub fn std_in(root: &Path, args: &[&str]) -> (i32, String, String) {
    let output = isolated(env!("CARGO_BIN_EXE_git-std"), root)
        .args(["--color", "never"])
        .args(args)
        .output()
        .unwrap();
    let text = |bytes| String::from_utf8(bytes).unwrap();
    let code = output.status.code().unwrap();
    (code, text(output.stdout), text(output.stderr))
}

/// A repository in which `git std doctor` finds no problem.
pub fn healthy() -> tempfile::TempDir {
    let repo = repository(&[(".git-std.toml", ""), (".git-blame-ignore-revs", "")]);
    let root = repo.path();
    std::fs::create_dir(root.join(".githooks")).unwrap();
    git(root, &["config", "core.hooksPath", ".githooks"]);
    let ignore = ["config", "blame.ignoreRevsFile", ".git-blame-ignore-revs"];
    git(root, &ignore);
    repo
}

/// Write the hook file `name` with an execute permission.
pub fn write_hook(root: &Path, name: &str, content: &str) {
    write(root, &format!(".githooks/{name}"), content);
    #[cfg(unix)]
    set_mode(&root.join(".githooks").join(name), 0o755);
}

#[cfg(unix)]
pub fn set_mode(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

/// The state of `hook` in `hook list` as text and as JSON. `doctor` gives the same state.
pub fn state(root: &Path, hook: &str) -> (String, bool) {
    let (_, _, list) = std_in(root, &["hook", "list"]);
    let start = format!("{hook} (");
    let line = list.lines().find(|line| line.trim().starts_with(&start));
    let label = line.unwrap().split(['[', ']']).nth(1).unwrap().to_owned();

    let (_, json, _) = std_in(root, &["hook", "list", "--format", "json"]);
    let hooks: serde_json::Value = serde_json::from_str(&json).unwrap();
    let enabled = enabled_in(&hooks, hook).unwrap();

    let (_, json, _) = std_in(root, &["doctor", "--format", "json"]);
    let doctor: serde_json::Value = serde_json::from_str(&json).unwrap();
    if let Some(in_doctor) = enabled_in(&doctor["sections"]["hooks"], hook) {
        assert_eq!(in_doctor, enabled, "{doctor}");
    }
    (label, enabled)
}

fn enabled_in(hooks: &serde_json::Value, hook: &str) -> Option<bool> {
    let mut hooks = hooks.as_array().unwrap().iter();
    hooks.find(|entry| entry["name"] == hook)?["enabled"].as_bool()
}

/// Whether `git commit` succeeds. The hooks find the `git-std` of this build.
pub fn commits(root: &Path) -> bool {
    let bin = Path::new(env!("CARGO_BIN_EXE_git-std")).parent().unwrap();
    let path = std::env::var_os("PATH").unwrap();
    let paths = std::iter::once(bin.to_path_buf()).chain(std::env::split_paths(&path));
    isolated("git", root)
        .env("PATH", std::env::join_paths(paths).unwrap())
        .args(["commit", "--allow-empty", "-m", "chore: test"])
        .output()
        .unwrap()
        .status
        .success()
}

/// Whether `git commit` runs the commands of the hook `pre-commit`.
pub fn runs(root: &Path) -> bool {
    write(root, ".githooks/pre-commit.hooks", "! touch \"$PWD/ran\"\n");
    commits(root);
    root.join("ran").exists()
}

/// The hints of `git std doctor`. The exit code is 1 if there is one.
pub fn hints(root: &Path) -> Vec<String> {
    let (code, _, output) = std_in(root, &["doctor"]);
    let hints = output.lines().filter(|line| line.contains("hint:"));
    let hints: Vec<_> = hints.map(str::to_owned).collect();
    assert_eq!(code, i32::from(!hints.is_empty()), "{output}");
    hints
}
