//! `git std tag` on the release commit of a monorepo bump.

mod tag_support;
use std::path::Path;
use tag_support::*;

const PACKAGES: &str =
    "monorepo=true\n[[packages]]\nname='a'\npath='one'\n[[packages]]\nname='b'\npath='two'\n";

const VERSION_FILES: [(&str, &str); 3] = [
    ("VERSION", "1.0.0\n"),
    ("one/VERSION", "1.0.0\n"),
    ("two/VERSION", "3.0.0\n"),
];

/// A monorepo at 1.0.0 with the package `a` at 1.0.0 in `one`, the package `b`
/// at 3.0.0 in `two`, and one new commit in both. `files` hold the versions.
fn monorepo(config: &str, files: &[(&str, &str)]) -> tempfile::TempDir {
    let r = repo(config, "1.0.0", "chore: initial");
    std::fs::remove_file(r.path().join("VERSION")).unwrap();
    for (name, content) in files {
        let path = r.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
    git(r.path(), &["add", "."]);
    git(r.path(), &["commit", "-m", "chore: add packages"]);
    for name in ["v1.0.0", "a@1.0.0", "b@3.0.0"] {
        git(r.path(), &["tag", name]);
    }
    for name in ["one/new", "two/new"] {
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
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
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
    ["v1.1.0", "a@1.1.0", "b@3.1.0"]
        .map(|name| (name.to_string(), state.to_string()))
        .to_vec()
}

#[test]
fn tags_of_a_bump_are_accepted_and_kept() {
    let r = monorepo(PACKAGES, &VERSION_FILES);
    bump(r.path(), &[]);
    let before = git(r.path(), &["show-ref", "--tags"]);

    assert_eq!(planned(r.path()), states("existing"));
    ok(tag(r.path(), &["HEAD"]));

    assert_eq!(git(r.path(), &["show-ref", "--tags"]), before);
}

#[test]
fn a_missing_package_tag_is_created_next_to_the_tags_of_a_bump() {
    let r = monorepo(PACKAGES, &VERSION_FILES);
    bump(r.path(), &[]);
    git(r.path(), &["tag", "--delete", "b@3.1.0"]);

    ok(tag(r.path(), &["HEAD"]));

    let annotation = |name: &str| {
        let format = "--format=%(contents)";
        git(r.path(), &["tag", "--list", format, name])
    };
    assert_eq!(annotation("a@1.1.0").trim(), "a 1.1.0");
    assert_eq!(annotation("b@3.1.0").trim(), "3.1.0");
    assert_eq!(planned(r.path()), states("existing"));
    let head = git(r.path(), &["rev-parse", "HEAD"]);
    assert_eq!(git(r.path(), &["rev-parse", "b@3.1.0^{}"]), head);
}

#[cfg(unix)]
#[test]
fn signed_tags_of_a_bump_are_accepted() {
    let r = monorepo(PACKAGES, &VERSION_FILES);
    let key = r.path().join(".git/signing-key");
    let key = key.to_str().unwrap();
    let output = std::process::Command::new("ssh-keygen")
        .args(["-q", "-t", "ed25519", "-N", "", "-f", key])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    git(r.path(), &["config", "gpg.format", "ssh"]);
    git(r.path(), &["config", "user.signingkey", key]);
    bump(r.path(), &["--sign"]);

    ok(tag(r.path(), &["HEAD", "--sign", "--dry-run"]));

    assert_eq!(planned(r.path()), states("existing"));
}

fn assert_refused(root: &Path, message: &str) {
    let output = tag(root, &["HEAD", "--dry-run"]);
    assert_eq!(output.status.code(), Some(1), "{message}: {output:?}");
    let text = String::from_utf8(output.stderr).unwrap();
    assert!(text.contains(message), "{message}: {text}");
}

#[test]
fn other_annotations_are_still_a_conflict() {
    let r = monorepo(PACKAGES, &VERSION_FILES);
    bump(r.path(), &["--no-tag"]);
    for (name, annotation) in [
        ("a@1.1.0", "b 1.1.0"),
        ("a@1.1.0", "one 1.1.0"),
        ("a@1.1.0", "a 1.0.0"),
        ("a@1.1.0", "a"),
        ("a@1.1.0", "a 1.1.0 extra"),
        ("a@1.1.0", "a 1.1.0\n\nnotes"),
        ("v1.1.0", "a 1.1.0"),
        ("v1.1.0", "root 1.1.0"),
        ("v1.1.0", "v1.1.0 1.1.0"),
    ] {
        git(r.path(), &["tag", "-a", name, "-m", annotation]);

        assert_refused(r.path(), "tag annotation conflict");

        git(r.path(), &["tag", "--delete", name]);
    }
}

#[test]
fn a_package_tag_with_another_target_type_or_name_is_a_conflict() {
    let r = monorepo(PACKAGES, &VERSION_FILES);
    bump(r.path(), &["--no-tag"]);
    let (name, annotation) = ("a@1.1.0", "a 1.1.0");

    git(r.path(), &["tag", "-a", name, "-m", annotation, "HEAD~1"]);
    assert_refused(r.path(), "tag target conflict");

    git(r.path(), &["tag", "--force", name]);
    assert_refused(r.path(), "is a lightweight tag");

    git(r.path(), &["tag", "-a", "other", "-m", annotation]);
    git(
        r.path(),
        &["update-ref", "refs/tags/a@1.1.0", "refs/tags/other"],
    );
    assert_refused(r.path(), "tag name conflict");
}

#[test]
fn paths_with_a_leading_dot_are_accepted() {
    let explicit = PACKAGES.replace("'one'", "'./one'").replace(
        "'two'",
        "'././two/'\nversion_files=[{path='{./app,./lib}.txt', regex='app (.*)'}]",
    );
    let explicit = format!("version_files=[{{path='./app.txt', regex='app (.*)'}}]\n{explicit}");
    let custom = [
        ("app.txt", "app 1.0.0\n"),
        ("one/VERSION", "1.0.0\n"),
        ("two/app.txt", "app 3.0.0\n"),
        ("two/lib.txt", "app 3.0.0\n"),
    ];
    let cargo = [
        ("Cargo.toml", "[workspace]\nmembers=['./one', './two']\n"),
        ("one/Cargo.toml", "[package]\nname='a'\nversion='1.0.0'\n"),
        ("two/Cargo.toml", "[package]\nname='b'\nversion='3.0.0'\n"),
        ("one/src/lib.rs", ""),
        ("two/src/lib.rs", ""),
    ];
    let node = [
        ("package.json", r#"{"workspaces": ["./one", "./two"]}"#),
        ("one/package.json", r#"{"name": "a", "version": "1.0.0"}"#),
        ("two/package.json", r#"{"name": "b", "version": "3.0.0"}"#),
    ];
    let deno = [
        (
            "deno.json",
            r#"{"version": "1.0.0", "workspace": ["./one", "./two"]}"#,
        ),
        ("one/deno.json", r#"{"name": "a", "version": "1.0.0"}"#),
        ("two/deno.json", r#"{"name": "b", "version": "3.0.0"}"#),
    ];
    for (config, files) in [
        (explicit.as_str(), &custom[..]),
        ("monorepo=true\n", &cargo),
        ("monorepo=true\n", &node),
        ("monorepo=true\n", &deno),
    ] {
        let r = monorepo(config, files);
        bump(r.path(), &[]);

        assert_eq!(planned(r.path()), states("existing"), "{config}{files:?}");
        if config == explicit {
            std::fs::write(r.path().join("two/lib.txt"), "app 3.0.0\n").unwrap();
            git(r.path(), &["commit", "--all", "--amend", "--no-edit"]);
            git(
                r.path(),
                &["tag", "--delete", "v1.1.0", "a@1.1.0", "b@3.1.0"],
            );
            assert_refused(r.path(), "mismatch in two/lib.txt");
        }
    }
}

#[test]
fn cargo_members_with_a_leading_dot_are_accepted_without_monorepo_mode() {
    let r = repo("", "1.0.0", "chore: initial");
    std::fs::create_dir(r.path().join("one")).unwrap();
    for (name, content) in [
        ("Cargo.toml", "[workspace]\nmembers=['./one']\n"),
        ("one/Cargo.toml", "[package]\nname='a'\nversion='1.0.0'\n"),
    ] {
        std::fs::write(r.path().join(name), content).unwrap();
    }
    git(r.path(), &["add", "."]);
    git(r.path(), &["commit", "-m", "chore(release): 1.0.0"]);

    ok(tag(r.path(), &["HEAD"]));
}

#[test]
fn paths_outside_the_repository_or_a_package_are_still_refused() {
    let r = monorepo(PACKAGES, &VERSION_FILES);
    bump(r.path(), &[]);
    let package_path = |path: &str| PACKAGES.replace("path='one'", &format!("path='{path}'"));
    let version_file =
        |path: &str| format!("version_files=[{{path='{path}', regex='(.*)'}}]\n{PACKAGES}");
    let mut configs = ["", "./../one", "one/..", "/one", "/"]
        .map(package_path)
        .to_vec();
    configs.extend(["./../x", "./{..,one}/x", r"one\VERSION"].map(version_file));
    configs.push(PACKAGES.replace(
        "path='two'",
        "path='two'\nversion_files=[{path='../one/VERSION', regex='(.*)'}]",
    ));
    for config in configs {
        std::fs::write(r.path().join(".git-std.toml"), &config).unwrap();
        git(r.path(), &["commit", "--all", "--amend", "--no-edit"]);

        assert_refused(r.path(), "unsafe release source path");
    }
}

#[test]
fn workspace_members_outside_the_repository_are_refused() {
    for config in ["", "monorepo=true\n"] {
        let list = r#"["../outside"]"#;
        let object = r#"{"packages": ["a", "../outside"]}"#;
        let deno_object = r#"{"members": ["../outside"]}"#;
        for (name, before, key, members) in [
            ("package.json", "", "workspaces", list),
            ("package.json", "\u{feff}", "workspaces", list),
            ("package.json", "", "workspaces", object),
            ("deno.json", "", "workspace", list),
            ("deno.json", "// c\n", "workspace", list),
            ("deno.json", "", "workspace", deno_object),
        ] {
            let r = repo(config, "1.0.0", "chore: initial");
            let manifest = format!(r#"{before}{{"version": "1.0.0", "{key}": {members}}}"#);
            std::fs::write(r.path().join(name), manifest).unwrap();
            git(r.path(), &["add", "."]);
            git(r.path(), &["commit", "-m", "chore(release): 1.0.0"]);

            assert_refused(r.path(), "unsafe release source path: ../outside");
        }
    }
}

#[test]
fn dots_and_slashes_inside_a_configured_path_are_ignored() {
    for path in ["one/./VERSION", "one//VERSION"] {
        let r = monorepo(
            &format!("version_files=[{{path='{path}', regex='(.*)'}}]\n"),
            &VERSION_FILES,
        );
        git(
            r.path(),
            &["commit", "--amend", "-m", "chore(release): 1.0.0"],
        );
        git(r.path(), &["tag", "--delete", "v1.0.0"]);

        ok(tag(r.path(), &["HEAD", "--dry-run"]));
        std::fs::write(r.path().join("one/VERSION"), "0.9.0\n").unwrap();
        git(r.path(), &["commit", "--all", "--amend", "--no-edit"]);
        assert_refused(r.path(), "mismatch in one/");
    }
}

/// Git does not create such trees, but they can be made by hand.
#[test]
fn tree_paths_with_dots_are_refused() {
    let r = repo("", "1.0.0", "chore(release): 1.0.0");
    let blob = git(r.path(), &["rev-parse", "HEAD:VERSION"]);
    let entries = r.path().join("entries");
    let make_tree = |entry: &str| {
        std::fs::write(&entries, entry).unwrap();
        let output = std::process::Command::new("git")
            .current_dir(r.path())
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .arg("mktree")
            .stdin(std::fs::File::open(&entries).unwrap())
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap().trim().to_string()
    };
    for path in ["./VERSION", "../VERSION", "one/./VERSION"] {
        let mut tree = make_tree(&format!("100644 blob {blob}\tVERSION\n"));
        for directory in path.split('/').rev().skip(1) {
            tree = make_tree(&format!("040000 tree {tree}\t{directory}\n"));
        }
        let message = "chore(release): 1.0.0";
        let commit = git(r.path(), &["commit-tree", &tree, "-m", message]);
        git(r.path(), &["update-ref", "refs/heads/main", &commit]);

        assert_refused(r.path(), &format!("unsafe release source path: {path}"));
    }
}
