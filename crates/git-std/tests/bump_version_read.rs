//! A version file that cannot be read stops the bump before it changes anything.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::Path;

/// Make Git ignore the configuration of the user and of the system.
const NO_USER_CONFIG: [(&str, &str); 2] = [
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
];

const CUSTOM: &str = "[[version_files]]\npath = \"app.txt\"\nregex = 'app (\\S+)'\n";
const MONOREPO: &str = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"a\"\n";
const PACKAGE_ENTRY: &str = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"a\"\n\
    [[packages.version_files]]\npath = \"app.txt\"\nregex = 'app (\\S+)'\n";
const CRATE: &str = "[package]\nname = \"a\"\nversion = \"1.0.0\"\n";
const WORKSPACE: &str = "[workspace]\nmembers = [\"a\"]\n";

fn git(path: &Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .args(args)
        .envs(NO_USER_CONFIG)
        .current_dir(path)
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap()
}

/// A repository with `files`, everything at version 1.0.0, and a new commit.
fn repository(files: &[(&str, Vec<u8>)]) -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    let path = repo.path();
    git(path, &["init", "--quiet", "--initial-branch=main"]);
    git(path, &["config", "user.name", "Test"]);
    git(path, &["config", "user.email", "test@test.com"]);
    git(path, &["config", "core.fileMode", "false"]);
    git(path, &["config", "core.excludesFile", "/dev/null"]);
    std::fs::create_dir(path.join("a")).unwrap();
    std::fs::write(path.join("a/change"), "").unwrap();
    for (name, content) in files {
        std::fs::write(path.join(name), content).unwrap();
    }
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", "feat: add"]);
    git(path, &["tag", "v1.0.0"]);
    git(path, &["tag", "a@1.0.0"]);
    std::fs::write(path.join("a/change"), "new").unwrap();
    git(path, &["commit", "--quiet", "-am", "feat: change"]);
    repo
}

fn bump(repo: &Path, args: &[&str]) -> std::process::Output {
    assert_cmd::Command::cargo_bin("git-std")
        .unwrap()
        .arg("bump")
        .args(args)
        .envs(NO_USER_CONFIG)
        .env("GIT_STD_NO_UPDATE_CHECK", "1")
        .env("CARGO_NET_OFFLINE", "true")
        .current_dir(repo)
        .output()
        .unwrap()
}

/// `content` with a comment, or a value in JSON, that is not valid UTF-8.
fn not_utf8(content: &str) -> Vec<u8> {
    match content.strip_prefix('{') {
        Some(rest) => [&b"{\"author\": \"\xff\", "[..], rest.as_bytes()].concat(),
        None => [&b"# \xff\n"[..], content.as_bytes()].concat(),
    }
}

fn assert_stops(repo: &Path, file: &str, cause: &str) {
    let state = || git(repo, &["log", "--all", "--format=%H %D"]) + &git(repo, &["status", "-s"]);
    let before = state();
    let expected = format!("cannot read {file}: {cause}");
    for args in [&[][..], &["--dry-run"]] {
        let output = bump(repo, args);
        assert_eq!(output.status.code(), Some(2), "{file} {args:?}: {output:?}");
        let text = String::from_utf8(output.stderr).unwrap();
        assert!(text.contains(&format!("error: {expected}")), "{text}");

        let output = bump(repo, &[args, &["--format", "json"]].concat());
        assert_eq!(output.status.code(), Some(2), "{file} {args:?}: {output:?}");
        let document: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let diagnostic = &document["diagnostics"][0];
        assert_eq!(diagnostic["code"], "GITSTD-IO-READ", "{document}");
        let message = diagnostic["message"].as_str().unwrap();
        assert!(message.starts_with(&expected), "{message}");
        assert_eq!(state(), before, "{file} {args:?}");
    }
}

/// Projects with a `VERSION` file in the root, a workspace member and a package.
fn plain_files() -> Vec<(Vec<(&'static str, &'static str)>, &'static str)> {
    let member = vec![
        ("Cargo.toml", WORKSPACE),
        ("a/Cargo.toml", CRATE),
        ("a/VERSION", "1.0.0\n"),
    ];
    let package = vec![(".git-std.toml", MONOREPO), ("a/VERSION", "1.0.0\n")];
    vec![
        (vec![("VERSION", "1.0.0\n")], "VERSION"),
        (member, "a/VERSION"),
        (package, "a/VERSION"),
    ]
}

/// The files of a project, and the one that cannot be read.
fn projects() -> Vec<(Vec<(&'static str, &'static str)>, &'static str)> {
    let member = vec![("Cargo.toml", WORKSPACE), ("a/Cargo.toml", CRATE)];
    let package = vec![(".git-std.toml", MONOREPO), ("a/Cargo.toml", CRATE)];
    let package_json = "{\"version\": \"1.0.0\"}";
    vec![
        (vec![("Cargo.toml", CRATE)], "Cargo.toml"),
        (member.clone(), "Cargo.toml"),
        (member, "a/Cargo.toml"),
        (vec![("package.json", package_json)], "package.json"),
        (
            vec![("gradle.properties", "VERSION_NAME=1.0.0\n")],
            "gradle.properties",
        ),
        (
            vec![(".git-std.toml", CUSTOM), ("app.txt", "app 1.0.0\n")],
            "app.txt",
        ),
        (package, "a/Cargo.toml"),
        (
            vec![
                (".git-std.toml", PACKAGE_ENTRY),
                ("a/app.txt", "app 1.0.0\n"),
            ],
            "a/app.txt",
        ),
        (
            vec![
                (".git-std.toml", MONOREPO),
                ("a/x", ""),
                ("Cargo.toml", CRATE),
            ],
            "Cargo.toml",
        ),
    ]
}

#[test]
fn a_file_without_permission_to_read() {
    for (files, file) in projects().into_iter().chain(plain_files()) {
        let files = files
            .iter()
            .map(|(name, text)| (*name, text.as_bytes().to_vec()));
        let repo = repository(&files.collect::<Vec<_>>());
        let path = repo.path().join(file);
        // Else Git reads the file again and reports a change.
        git(repo.path(), &["update-index", "--assume-unchanged", file]);
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o000)).unwrap();
        assert_stops(repo.path(), file, "Permission denied");
    }
}

#[test]
fn a_file_that_is_not_utf8() {
    for (files, file) in projects() {
        let content = |name: &str, text: &str| {
            if name == file {
                not_utf8(text)
            } else {
                text.into()
            }
        };
        let files = files
            .iter()
            .map(|(name, text)| (*name, content(name, text)));
        let repo = repository(&files.collect::<Vec<_>>());
        assert_stops(repo.path(), file, "stream did not contain valid UTF-8");
    }
}

/// The bump does not change these files.
#[test]
fn a_file_without_a_version_of_the_release() {
    let private = "[package]\nname = \"a\"\nversion = \"0.1.0\"\npublish = false\n";
    for files in [
        vec![("gradle.properties", not_utf8("org.gradle.daemon=true\n"))],
        vec![
            ("Cargo.toml", WORKSPACE.into()),
            ("a/Cargo.toml", not_utf8(private)),
        ],
    ] {
        let repo = repository(&files);
        let output = bump(repo.path(), &[]);
        assert!(output.status.success(), "{output:?}");
        assert!(git(repo.path(), &["tag"]).contains("v1.1.0"));
    }
}

/// The bump reads the version of a project that uses Poetry a second time.
#[test]
fn a_poetry_project_without_a_version_that_is_not_utf8() {
    let files = [
        ("pyproject.toml", not_utf8("[project]\nname = \"a\"\n")),
        ("poetry.lock", Vec::new()),
        ("VERSION", b"1.0.0\n".to_vec()),
    ];
    let repo = repository(&files);
    let cause = "stream did not contain valid UTF-8";
    assert_stops(repo.path(), "pyproject.toml", cause);
}

/// In UTF-16, the version is not visible to the built-in update.
#[test]
fn a_file_in_utf16() {
    let little = "1.0.0\n".encode_utf16().flat_map(u16::to_le_bytes);
    let big = "1.0.0\n".encode_utf16().flat_map(u16::to_be_bytes);
    for content in [
        [0xff, 0xfe].into_iter().chain(little).collect::<Vec<u8>>(),
        [0xfe, 0xff].into_iter().chain(big).collect(),
    ] {
        for (files, file) in plain_files() {
            let bytes = |name: &str, text: &str| {
                if name == file {
                    content.clone()
                } else {
                    text.into()
                }
            };
            let files = files.iter().map(|(name, text)| (*name, bytes(name, text)));
            let repo = repository(&files.collect::<Vec<_>>());
            let cause = "stream did not contain valid UTF-8";
            assert_stops(repo.path(), file, cause);
        }
    }
}

/// The version is visible, but the file is not text.
#[test]
fn a_plain_file_with_one_byte_that_is_not_utf8() {
    let repo = repository(&[("VERSION", b"1.0.0\xa0\n".to_vec())]);
    let cause = "stream did not contain valid UTF-8";
    assert_stops(repo.path(), "VERSION", cause);
}

/// The error comes before the new branch and its commit.
#[test]
fn a_stable_bump_does_not_create_the_branch() {
    for config in ["", MONOREPO] {
        let files = [
            (".git-std.toml", config.into()),
            ("package.json", not_utf8("{\"version\": \"1.0.0\"}")),
        ];
        let repo = repository(&files);
        let state = || git(repo.path(), &["log", "--all", "--format=%H %D"]);
        let before = state();
        for args in [&["--stable"][..], &["--stable", "--dry-run"]] {
            let output = bump(repo.path(), args);
            assert_eq!(output.status.code(), Some(2), "{args:?}: {output:?}");
            let text = String::from_utf8(output.stderr).unwrap();
            assert!(text.contains("error: cannot read package.json"), "{text}");
            assert_eq!(state(), before);
        }
    }
}
