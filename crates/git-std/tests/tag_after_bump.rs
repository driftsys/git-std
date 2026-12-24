//! `git std tag` on the release commit of a monorepo bump.

mod tag_support;
use std::path::Path;
use tag_support::*;

const PACKAGES: &str =
    "monorepo=true\n[[packages]]\nname='a'\npath='a'\n[[packages]]\nname='b'\npath='b'\n";

/// A monorepo with the packages `a` and `b` at 1.0.0 and one new commit in both.
/// `files` are the files with the versions, or `VERSION` files if it is empty.
fn monorepo(config: &str, files: &[(&str, &str)]) -> tempfile::TempDir {
    let r = repo(config, "1.0.0", "chore: initial");
    git(r.path(), &["config", "tag.gpgSign", "false"]);
    git(r.path(), &["config", "commit.gpgSign", "false"]);
    let versions = [("a/VERSION", "1.0.0\n"), ("b/VERSION", "1.0.0\n")];
    if !files.is_empty() {
        std::fs::remove_file(r.path().join("VERSION")).unwrap();
    }
    for (name, content) in if files.is_empty() { &versions } else { files } {
        let path = r.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
    git(r.path(), &["add", "."]);
    git(r.path(), &["commit", "-m", "chore: add packages"]);
    for name in ["v1.0.0", "a@1.0.0", "b@1.0.0"] {
        git(r.path(), &["tag", name]);
    }
    for name in ["a/new", "b/new"] {
        std::fs::write(r.path().join(name), "new\n").unwrap();
    }
    git(r.path(), &["add", "."]);
    git(r.path(), &["commit", "-m", "feat: add"]);
    r
}

fn bump(root: &Path, args: &[&str]) {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_git-std"))
        .current_dir(root)
        .arg("bump")
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
}

/// The name and the local state of each planned tag.
fn planned(root: &Path) -> Vec<(String, String)> {
    let plan = ok(tag(root, &["HEAD", "--dry-run", "--format", "json"]));
    let tags = plan["tags"].as_array().unwrap().iter();
    tags.map(|tag| {
        let text = |key: &str| tag[key].as_str().unwrap().to_string();
        (text("name"), text("local"))
    })
    .collect()
}

fn states(state: &str) -> Vec<(String, String)> {
    ["v1.1.0", "a@1.1.0", "b@1.1.0"]
        .map(|name| (name.to_string(), state.to_string()))
        .to_vec()
}

#[test]
fn tags_of_a_bump_are_accepted_and_kept() {
    let r = monorepo(PACKAGES, &[]);
    bump(r.path(), &[]);
    let before = git(r.path(), &["show-ref", "--tags"]);

    assert_eq!(planned(r.path()), states("existing"));
    ok(tag(r.path(), &["HEAD"]));

    assert_eq!(git(r.path(), &["show-ref", "--tags"]), before);
}

#[test]
fn a_missing_package_tag_is_created_next_to_the_tags_of_a_bump() {
    let r = monorepo(PACKAGES, &[]);
    bump(r.path(), &[]);
    git(r.path(), &["tag", "--delete", "b@1.1.0"]);

    ok(tag(r.path(), &["HEAD"]));

    // The tag of the bump and the new tag have different annotations.
    assert_eq!(planned(r.path()), states("existing"));
    let head = git(r.path(), &["rev-parse", "HEAD"]);
    assert_eq!(git(r.path(), &["rev-parse", "b@1.1.0^{}"]), head);
}

#[test]
fn other_annotations_are_still_a_conflict() {
    let r = monorepo(PACKAGES, &[]);
    bump(r.path(), &["--no-tag"]);
    for (name, annotation) in [
        ("a@1.1.0", "b 1.1.0"),
        ("a@1.1.0", "a 1.0.0"),
        ("a@1.1.0", "a"),
        ("v1.1.0", "root 1.1.0"),
        ("v1.1.0", "v1.1.0 1.1.0"),
    ] {
        git(r.path(), &["tag", "-a", name, "-m", annotation]);

        let output = tag(r.path(), &["HEAD", "--dry-run"]);

        assert_eq!(output.status.code(), Some(1), "{annotation}: {output:?}");
        let text = String::from_utf8(output.stderr).unwrap();
        assert!(text.contains("tag annotation conflict"), "{text}");
        git(r.path(), &["tag", "--delete", name]);
    }
}

#[test]
fn paths_with_a_leading_dot_are_accepted() {
    let explicit = PACKAGES.replace("path='a'", "path='./a'").replace(
        "path='b'",
        "path='./b'\nversion_files=[{path='./app.txt', regex='app (.*)'}]",
    );
    let cargo = |name: &str| format!("[package]\nname='{name}'\nversion='1.0.0'\nedition='2021'\n");
    let cargo = [
        (
            "Cargo.toml",
            "[workspace]\nmembers=['./a', './b']\n".to_string(),
        ),
        ("a/Cargo.toml", cargo("a")),
        ("b/Cargo.toml", cargo("b")),
        ("a/src/lib.rs", String::new()),
        ("b/src/lib.rs", String::new()),
    ];
    let node = [
        (
            "package.json",
            r#"{"workspaces": ["./a", "./b"]}"#.to_string(),
        ),
        (
            "a/package.json",
            r#"{"name": "a", "version": "1.0.0"}"#.to_string(),
        ),
        (
            "b/package.json",
            r#"{"name": "b", "version": "1.0.0"}"#.to_string(),
        ),
    ];
    let custom = [
        ("a/VERSION", "1.0.0\n".to_string()),
        ("b/app.txt", "app 1.0.0\n".to_string()),
    ];
    for (config, files) in [
        (explicit.as_str(), &custom[..]),
        ("monorepo=true\n", &cargo),
        ("monorepo=true\n", &node),
    ] {
        let files: Vec<_> = files.iter().map(|(n, c)| (*n, c.as_str())).collect();
        let r = monorepo(config, &files);
        bump(r.path(), &[]);

        assert_eq!(planned(r.path()), states("existing"), "{config}{files:?}");
    }
}

#[test]
fn paths_outside_a_package_directory_are_still_refused() {
    let r = monorepo(PACKAGES, &[]);
    bump(r.path(), &[]);
    for path in [".", "./", "./../a", "a/..", "/a"] {
        let config = PACKAGES.replace("path='a'", &format!("path='{path}'"));
        std::fs::write(r.path().join(".git-std.toml"), config).unwrap();
        git(r.path(), &["commit", "--all", "--amend", "--no-edit"]);

        let output = tag(r.path(), &["HEAD", "--dry-run"]);

        assert_eq!(output.status.code(), Some(1), "{path}: {output:?}");
        let text = String::from_utf8(output.stderr).unwrap();
        assert!(text.contains("unsafe release source path"), "{text}");
    }
}
