//! Repositories for the tests of the changelog.
#![allow(dead_code)] // Each test file uses a part of this module.

use std::path::Path;
use std::process::{Command, Output};

/// Runs `program` at `hour` of the same day.
fn run(dir: &Path, program: &str, args: &[&str], hour: u32) -> Output {
    let date = format!("2026-01-{:02}T{:02}:00:00Z", 1 + hour / 24, hour % 24);
    Command::new(program)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_STD_NO_UPDATE_CHECK", "1")
        .env("GIT_COMMITTER_DATE", &date)
        .env("GIT_AUTHOR_DATE", &date)
        .current_dir(dir)
        .output()
        .unwrap()
}

pub fn git(dir: &Path, hour: u32, args: &[&str]) -> String {
    let output = run(dir, "git", args, hour);
    assert!(output.status.success(), "{args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap()
}

pub fn git_std(dir: &Path, args: &[&str]) -> Output {
    let program = assert_cmd::cargo::cargo_bin("git-std");
    run(dir, program.to_str().unwrap(), args, 500)
}

/// The text of standard output, then the one of standard error.
pub fn succeeds(dir: &Path, args: &[&str]) -> [String; 2] {
    let output = git_std(dir, args);
    assert!(output.status.success(), "{args:?}: {output:?}");
    [output.stdout, output.stderr].map(|text| String::from_utf8(text).unwrap())
}

/// An empty repository with `files`, which are not committed yet.
pub fn repository(files: &[(&str, &str)]) -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    let dir = repo.path();
    git(dir, 0, &["init", "--quiet", "--initial-branch=main"]);
    for (key, value) in [
        ("user.name", "Test"),
        ("user.email", "test@example.com"),
        ("core.autocrlf", "false"),
        ("remote.origin.url", "https://github.com/o/r.git"),
    ] {
        git(dir, 0, &["config", key, value]);
    }
    for (path, content) in files {
        write(dir, path, content);
    }
    repo
}

pub fn write(dir: &Path, path: &str, content: &str) {
    let path = dir.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

pub fn read(dir: &Path, path: &str) -> String {
    std::fs::read_to_string(dir.join(path)).unwrap()
}

/// Commit all files at `hour`, with a change of `file`, and add `tag` if it is not empty.
pub fn commit(dir: &Path, hour: u32, message: &str, file: &str, tag: &str) {
    write(dir, file, message);
    git(dir, hour, &["add", "--all"]);
    git(dir, hour, &["commit", "--quiet", "-m", message]);
    if !tag.is_empty() {
        git(dir, hour, &["tag", "-a", "-m", tag, tag]);
    }
}

/// The headings of the sections, without the date, each with the subjects of its entries.
pub fn sections(changelog: &str) -> Vec<(String, Vec<String>)> {
    let mut sections: Vec<(String, Vec<String>)> = Vec::new();
    for line in changelog.lines() {
        if let Some(heading) = line.strip_prefix("## ") {
            let name = heading.split(" (").next().unwrap();
            let name = name.trim_matches(['[', ']']).to_string();
            sections.push((name, Vec::new()));
        } else if let Some(entry) = line.strip_prefix("- ") {
            let subject = entry.split(" (").next().unwrap().to_string();
            sections.last_mut().unwrap().1.push(subject);
        }
    }
    sections
}

/// `text` has the sections `expected`: a heading, and the subjects separated by spaces.
#[track_caller]
pub fn assert_sections(text: &str, expected: &[(&str, &str)]) {
    let found = sections(text);
    let found: Vec<_> = found
        .iter()
        .map(|(name, entries)| (name.as_str(), entries.join(" ")))
        .collect();
    let expected: Vec<_> = expected
        .iter()
        .map(|(name, entries)| (*name, entries.to_string()))
        .collect();
    assert_eq!(found, expected, "{text}");
}

/// The target of the link in the heading `name`.
pub fn link<'a>(changelog: &'a str, name: &str) -> Option<&'a str> {
    let start = format!("[{name}]: https://github.com/o/r/compare/");
    changelog.lines().find_map(|line| line.strip_prefix(&start))
}
