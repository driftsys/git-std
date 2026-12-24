//! A version file that cannot be written stops the bump before the release
//! commit.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use assert_cmd::Command;

/// Make Git ignore the configuration of the user and of the system.
const NO_USER_CONFIG: [(&str, &str); 2] = [
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
];

const MONOREPO: &str = "monorepo = true\n\
    [[packages]]\nname = \"a\"\npath = \"crates/a\"\n\
    [[packages]]\nname = \"b\"\npath = \"crates/b\"\n";
const CARGO_A: &str = "[package]\nname = \"a\"\nversion = \"1.0.0\"\n";
const CARGO_B: &str = "[package]\nname = \"b\"\nversion = \"1.0.0\"\n";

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

/// Create a repository with `files`, everything at version 1.0.0, and one new
/// commit in the package `a`.
fn repository(files: &[(&str, &str)]) -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    let path = repo.path();
    let write = |name: &str, content: &str| {
        let file = path.join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, content).unwrap();
    };
    git(path, &["init", "--quiet", "--initial-branch=main"]);
    git(path, &["config", "user.name", "Test"]);
    git(path, &["config", "user.email", "test@test.com"]);
    git(path, &["config", "core.fileMode", "false"]);
    for (name, content) in files {
        write(name, content);
    }
    write(".githooks/post-version.hooks", "touch post-version-ran\n");
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", "chore: initialize"]);
    for tag in ["v1.0.0", "a@1.0.0", "b@1.0.0"] {
        git(path, &["tag", tag]);
    }
    // As if the package managers were installed, but failed.
    for tool in ["yarn", "poetry"] {
        write(&format!(".git/tools/{tool}"), "#!/bin/sh\nexit 1\n");
        let file = path.join(".git/tools").join(tool);
        std::fs::set_permissions(file, PermissionsExt::from_mode(0o755)).unwrap();
    }
    write("crates/a/change", "new\n");
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", "feat: add"]);
    repo
}

fn bump(repo: &Path, args: &[&str]) -> std::process::Output {
    let path = format!("{}:/usr/bin:/bin", repo.join(".git/tools").display());
    Command::cargo_bin("git-std")
        .unwrap()
        .arg("bump")
        .args(args)
        .envs(NO_USER_CONFIG)
        .env("CARGO_NET_OFFLINE", "true")
        .env("PATH", path)
        .env_remove("GIT_STD_SKIP_HOOKS")
        .current_dir(repo)
        .output()
        .unwrap()
}

fn make_read_only(file: &Path) {
    std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o444)).unwrap();
}

/// Make `file` read-only, and check that the bump stops at this file.
fn assert_stops(files: &[(&str, &str)], file: &str) {
    assert_stops_with_root_tag(files, file, None);
}

/// With `root_tag` on the last commit, the root gets no new version.
fn assert_stops_with_root_tag(files: &[(&str, &str)], file: &str, root_tag: Option<&str>) {
    for is_json in [true, false] {
        let repo = repository(files);
        if let Some(tag) = root_tag {
            git(repo.path(), &["tag", tag]);
        }
        let tags = git(repo.path(), &["tag"]);
        make_read_only(&repo.path().join(file));

        let args: &[&str] = if is_json { &["--format", "json"] } else { &[] };
        let output = bump(repo.path(), args);

        assert_eq!(output.status.code(), Some(2), "{file}: {output:?}");
        let expected = format!("cannot write {file}: Permission denied");
        if is_json {
            let document: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
            assert_eq!(document["status"], "error", "{document}");
            assert_eq!(document["diagnostics"][0]["code"], "GITSTD-IO-WRITE");
            let text = document["diagnostics"][0]["message"].as_str().unwrap();
            assert!(text.starts_with(&expected), "{expected}: {text}");
        } else {
            assert_eq!(output.stdout, b"");
            let text = String::from_utf8(output.stderr).unwrap();
            assert!(text.contains(&format!("error: {expected}")), "{text}");
        }
        assert_eq!(
            git(repo.path(), &["log", "-1", "--format=%s"]),
            "feat: add\n"
        );
        assert_eq!(git(repo.path(), &["tag"]), tags);
        assert!(!repo.path().join("post-version-ran").exists());
        for directory in ["", "crates/a"] {
            let changelog = repo.path().join(directory).join("CHANGELOG.md");
            assert!(!changelog.exists(), "{directory}");
        }
    }
}

#[test]
fn the_version_file_of_a_repository_with_one_package() {
    let config = (".git-std.toml", "monorepo = false\n");
    for (file, content) in [
        ("VERSION", "1.0.0\n"),
        ("Cargo.toml", CARGO_A),
        (
            "package.json",
            "{\"name\": \"a\", \"version\": \"1.0.0\"}\n",
        ),
        ("deno.json", "{\"name\": \"a\", \"version\": \"1.0.0\"}\n"),
        (
            "pyproject.toml",
            "[project]\nname = \"a\"\nversion = \"1.0.0\"\n",
        ),
        ("pubspec.yaml", "name: a\nversion: 1.0.0\n"),
        ("gradle.properties", "VERSION_NAME=1.0.0\nVERSION_CODE=1\n"),
        ("project.toml", "name = \"a\"\nversion = \"1.0.0\"\n"),
    ] {
        let files = [config, (file, content)];
        assert_stops(&files, file);
    }
}

#[test]
fn a_plain_version_file_next_to_a_manifest() {
    let config = (".git-std.toml", "monorepo = false\n");
    let files = [config, ("Cargo.toml", CARGO_A), ("VERSION", "1.0.0\n")];
    assert_stops(&files, "VERSION");
}

#[test]
fn a_custom_version_file() {
    let config = "[[version_files]]\npath = \"app.txt\"\nregex = 'app (\\S+)'\n";
    let files = [(".git-std.toml", config), ("app.txt", "app 1.0.0\n")];
    assert_stops(&files, "app.txt");
}

#[test]
fn a_member_of_a_cargo_workspace() {
    let root = "[workspace]\nmembers = [\"crates/*\"]\n";
    let files = [
        ("Cargo.toml", root),
        ("crates/a/Cargo.toml", CARGO_A),
        ("crates/b/Cargo.toml", CARGO_B),
    ];
    assert_stops(&files, "crates/b/Cargo.toml");
}

#[test]
fn the_dependencies_of_a_cargo_workspace() {
    let root = "[workspace]\nmembers = [\"crates/*\"]\n\
        [workspace.dependencies]\na = { path = \"crates/a\", version = \"1.0.0\" }\n";
    let members = [
        ("crates/a/Cargo.toml", CARGO_A),
        ("crates/b/Cargo.toml", CARGO_B),
    ];
    for (config, root_tag) in [
        ("monorepo = false\n", None),
        ("monorepo = true\n", None),
        ("monorepo = true\n", Some("v1.0.1")),
    ] {
        let mut files = vec![(".git-std.toml", config), ("Cargo.toml", root)];
        files.extend(members);
        assert_stops_with_root_tag(&files, "Cargo.toml", root_tag);
    }
}

#[test]
fn a_version_file_in_a_monorepo() {
    let files = [
        (".git-std.toml", MONOREPO),
        ("VERSION", "1.0.0\n"),
        ("crates/a/VERSION", "1.0.0\n"),
        ("crates/b/VERSION", "1.0.0\n"),
    ];
    for file in ["VERSION", "crates/a/VERSION"] {
        assert_stops(&files, file);
    }
}

#[test]
fn a_version_file_of_a_package_that_is_not_released() {
    let files = [
        (".git-std.toml", MONOREPO),
        ("crates/a/VERSION", "1.0.0\n"),
        ("crates/b/VERSION", "1.0.0\n"),
    ];
    let repo = repository(&files);
    make_read_only(&repo.path().join("crates/b/VERSION"));

    let output = bump(repo.path(), &[]);

    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        git(repo.path(), &["show", "a@1.1.0:crates/a/VERSION"]),
        "1.1.0\n"
    );
}

/// The built-in update writes these files, also after `yarn` or `poetry` failed.
#[test]
fn the_version_file_of_a_project_with_a_lock_file_or_another_format() {
    let node = "{\"name\": \"a\", \"version\": \"1.0.0\"}\n";
    let poetry = "[tool.poetry]\nname = \"a\"\nversion = \"1.0.0\"\n";
    let python = "[project]\nname = \"a\"\nversion = \"1.0.0\"\n";
    for (file, content, lock) in [
        ("package.json", node, "yarn.lock"),
        ("package.json", node, "pnpm-lock.yaml"),
        ("pyproject.toml", python, "poetry.lock"),
        ("pyproject.toml", poetry, "poetry.lock"),
        ("project.json", node, "other"),
        ("project.yaml", "name: a\nversion: 1.0.0\n", "other"),
    ] {
        assert_stops(&[(file, content), (lock, "")], file);
    }
}

#[test]
fn the_shared_version_of_a_cargo_workspace() {
    let root =
        "[workspace]\nmembers = [\"crates/*\"]\n\n[workspace.package]\nversion = \"1.0.0\"\n";
    let member = "[package]\nname = \"a\"\nversion.workspace = true\n";
    let files = [("Cargo.toml", root), ("crates/a/Cargo.toml", member)];
    assert_stops(&files, "Cargo.toml");
}

#[test]
fn a_cargo_or_custom_version_file_in_a_monorepo() {
    let root = "[workspace]\nmembers = [\"crates/*\"]\n";
    let crates = [
        (".git-std.toml", MONOREPO),
        ("Cargo.toml", root),
        ("crates/a/Cargo.toml", CARGO_A),
        ("crates/b/Cargo.toml", CARGO_B),
        (
            "crates/c/Cargo.toml",
            "[package]\nname = \"c\"\nversion = \"1.0.0\"\n",
        ),
    ];
    assert_stops(&crates, "crates/a/Cargo.toml");
    // This member is not a package, so it gets the root version.
    assert_stops(&crates, "crates/c/Cargo.toml");

    let config = "monorepo = true\n\
        [[version_files]]\npath = \"root.txt\"\nregex = 'app (\\S+)'\n\
        [[packages]]\nname = \"a\"\npath = \"crates/a\"\n\
        [[packages.version_files]]\npath = \"app.txt\"\nregex = 'app (\\S+)'\n";
    let custom = [
        (".git-std.toml", config),
        ("root.txt", "app 1.0.0\n"),
        ("crates/a/app.txt", "app 1.0.0\n"),
    ];
    assert_stops(&custom, "root.txt");
    assert_stops(&custom, "crates/a/app.txt");
}

#[test]
fn files_after_the_failure_do_not_change_and_files_before_it_stay_changed() {
    let config = "[[version_files]]\npath = \"first.txt\"\nregex = 'app (\\S+)'\n\
        [[version_files]]\npath = \"locked.txt\"\nregex = 'app (\\S+)'\n\
        [[version_files]]\npath = \"last.txt\"\nregex = 'app (\\S+)'\n";
    let content = "app 1.0.0\n";
    let repo = repository(&[
        (".git-std.toml", config),
        ("first.txt", content),
        ("locked.txt", content),
        ("last.txt", content),
    ]);
    make_read_only(&repo.path().join("locked.txt"));

    let output = bump(repo.path(), &[]);

    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let read = |file: &str| std::fs::read_to_string(repo.path().join(file)).unwrap();
    assert_eq!(read("first.txt"), "app 1.1.0\n");
    assert_eq!(read("last.txt"), content);
}

/// These files give only a warning if the bump cannot read them.
#[test]
fn a_version_file_that_cannot_be_read_gives_a_warning() {
    let config = "[[version_files]]\npath = \"app.txt\"\nregex = 'app (\\S+)'\n";
    let root = "[workspace]\nmembers = [\"crates/*\"]\n";
    for (files, file) in [
        (vec![("VERSION", "1.0.0\n")], "VERSION"),
        (
            vec![(".git-std.toml", config), ("app.txt", "app 1.0.0\n")],
            "app.txt",
        ),
        (
            vec![
                ("Cargo.toml", root),
                ("crates/a/Cargo.toml", CARGO_A),
                ("crates/b/Cargo.toml", CARGO_B),
            ],
            "crates/b/Cargo.toml",
        ),
    ] {
        let repo = repository(&files);
        let content = [&b"\xff\xfe "[..], files.last().unwrap().1.as_bytes()].concat();
        std::fs::write(repo.path().join(file), content).unwrap();
        git(repo.path(), &["commit", "--quiet", "-am", "chore: change"]);

        let output = bump(repo.path(), &[]);

        assert!(output.status.success(), "{file}: {output:?}");
        let text = String::from_utf8(output.stderr).unwrap();
        let is_named = |line: &str| line.starts_with("warning: ") && line.contains(file);
        assert!(text.lines().any(is_named), "{file}: {text}");
        assert!(git(repo.path(), &["tag"]).contains("v1.1.0"));
    }
}

#[test]
fn members_that_get_no_new_version() {
    let root = "[workspace]\nmembers = [\"crates/*\"]\n";
    let private = "[package]\nname = \"c\"\nversion = \"1.0.0\"\npublish = false\n";
    let repo = repository(&[
        (".git-std.toml", MONOREPO),
        ("Cargo.toml", root),
        ("crates/a/Cargo.toml", CARGO_A),
        ("crates/b/Cargo.toml", CARGO_B),
        ("crates/c/Cargo.toml", private),
    ]);
    make_read_only(&repo.path().join("crates/b/Cargo.toml"));
    make_read_only(&repo.path().join("crates/c/Cargo.toml"));

    let output = bump(repo.path(), &[]);

    assert!(output.status.success(), "{output:?}");
    assert!(git(repo.path(), &["tag"]).contains("v1.1.0"));
    assert!(repo.path().join("post-version-ran").exists());
    for (name, content) in [("b", CARGO_B), ("c", private)] {
        let file = repo.path().join(format!("crates/{name}/Cargo.toml"));
        assert_eq!(std::fs::read_to_string(file).unwrap(), content);
    }
}

/// The stable branch has its own commit before the release.
#[test]
fn a_bump_with_a_stable_branch() {
    let repo = repository(&[("VERSION", "1.0.0\n")]);
    make_read_only(&repo.path().join("VERSION"));
    let tags = git(repo.path(), &["tag"]);

    let output = bump(repo.path(), &["--stable", "--yes"]);

    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let text = String::from_utf8(output.stderr).unwrap();
    assert!(text.contains("error: cannot write VERSION: "), "{text}");
    assert!(!text.contains("Push stable"), "{text}");
    let last = |branch: &str| git(repo.path(), &["log", "-1", "--format=%s", branch]);
    assert_eq!(last("main"), "feat: add\n");
    assert_eq!(last("stable-v1.0"), "chore(release): stabilize v1.0\n");
    assert_eq!(git(repo.path(), &["branch", "--show-current"]), "main\n");
    assert_eq!(git(repo.path(), &["tag"]), tags);
}

/// `c` gets no new version, only a new dependency on `a`.
#[test]
fn a_manifest_in_which_only_dependencies_change() {
    let root = "[workspace]\nmembers = [\"crates/*\"]\n";
    let c = "[package]\nname = \"c\"\nversion = \"0.1.0\"\npublish = false\n\n\
        [dependencies]\na = { path = \"../a\", version = \"1.0.0\" }\n";
    for config in ["", MONOREPO] {
        let files = [
            (".git-std.toml", config),
            ("Cargo.toml", root),
            ("crates/a/Cargo.toml", CARGO_A),
            ("crates/b/Cargo.toml", CARGO_B),
            ("crates/c/Cargo.toml", c),
        ];
        assert_stops(&files, "crates/c/Cargo.toml");
    }
}
