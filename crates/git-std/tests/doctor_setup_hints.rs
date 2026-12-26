//! The hints of `git std doctor` for a clone without setup, and for files that
//! it cannot read.

use std::path::Path;

use assert_cmd::Command;

fn git(dir: &Path, args: &[&str]) {
    let status = std::process::Command::new("git")
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .args(args)
        .status()
        .unwrap();
    assert!(status.success());
}

/// A repository with all setup done, so that doctor has no hint.
fn configured_repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init", "--quiet"]);
    git(root, &["config", "core.excludesFile", "/dev/null"]);
    std::fs::create_dir(root.join(".githooks")).unwrap();
    git(root, &["config", "core.hooksPath", ".githooks"]);
    std::fs::write(root.join(".git-std.toml"), "").unwrap();
    std::fs::write(root.join(".git-blame-ignore-revs"), "").unwrap();
    let ignore_revs = ".git-blame-ignore-revs";
    git(root, &["config", "blame.ignoreRevsFile", ignore_revs]);
    dir
}

/// Run doctor and return its exit code and its hints.
fn doctor_hints(root: &Path) -> (Option<i32>, Vec<String>) {
    let output = Command::cargo_bin("git-std")
        .unwrap()
        .current_dir(root)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .args(["doctor", "--format", "json"])
        .output()
        .unwrap();
    let document: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let hints = document["hints"]
        .as_array()
        .unwrap()
        .iter()
        .map(|hint| hint.as_str().unwrap().to_owned())
        .collect();
    (output.status.code(), hints)
}

#[test]
fn a_clone_without_hooks_path_is_told_to_run_bootstrap() {
    for configure in [None, Some("other")] {
        let repo = configured_repo();
        match configure {
            None => git(repo.path(), &["config", "--unset", "core.hooksPath"]),
            Some(path) => git(repo.path(), &["config", "core.hooksPath", path]),
        }

        let (code, hints) = doctor_hints(repo.path());

        assert_eq!(code, Some(1), "{hints:?}");
        assert_eq!(hints.len(), 1, "{hints:?}");
        assert!(hints[0].contains("run 'git std bootstrap'"), "{hints:?}");
    }
}

/// `bootstrap.hooks` is not in the list of hooks, but a fresh clone runs it.
#[test]
fn a_hook_file_that_is_not_utf8_is_reported() {
    for name in ["pre-commit", "post-bump", "bootstrap"] {
        let repo = configured_repo();
        let file = format!(".githooks/{name}.hooks");
        std::fs::write(repo.path().join(&file), b"! echo \xff\n").unwrap();

        let (code, hints) = doctor_hints(repo.path());

        assert_eq!(code, Some(1), "{name}: {hints:?}");
        assert_eq!(hints.len(), 1, "{name}: {hints:?}");
        let message = format!("cannot read {file}: ");
        assert!(hints[0].starts_with(&message), "{hints:?}");
        Command::cargo_bin("git-std")
            .unwrap()
            .current_dir(repo.path())
            .arg("doctor")
            .assert()
            .code(1)
            .stderr(predicates::str::contains(message));
    }
}

/// A directory cannot be read as a file, also when the tests run as root.
#[test]
fn an_attributes_file_that_cannot_be_read_is_reported_once() {
    let repo = configured_repo();
    let file = repo.path().join("sub/.gitattributes");
    std::fs::create_dir(repo.path().join("sub")).unwrap();
    std::fs::write(&file, "*.txt text\n").unwrap();
    git(repo.path(), &["add", "sub/.gitattributes"]);
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir(&file).unwrap();

    let (code, hints) = doctor_hints(repo.path());

    assert_eq!(code, Some(1), "{hints:?}");
    assert_eq!(hints.len(), 1, "{hints:?}");
    assert!(
        hints[0].starts_with("cannot read sub/.gitattributes: "),
        "{hints:?}"
    );
}

#[test]
fn a_configuration_that_cannot_be_read_is_reported() {
    for is_directory in [false, true] {
        let repo = configured_repo();
        let path = repo.path().join(".git-std.toml");
        if is_directory {
            std::fs::remove_file(&path).unwrap();
            std::fs::create_dir(&path).unwrap();
        } else {
            std::fs::write(&path, b"# \xff\n").unwrap();
        }

        let (code, hints) = doctor_hints(repo.path());

        assert_eq!(code, Some(1), "{hints:?}");
        assert_eq!(hints.len(), 1, "{hints:?}");
        let message = "cannot read .git-std.toml: ";
        assert!(hints[0].starts_with(message), "{hints:?}");
    }
}

/// A shim of git-std runs the commands of a file that is gone.
#[test]
fn a_deleted_hook_file_with_an_active_shim_is_reported() {
    let repo = configured_repo();
    let shim = repo.path().join(".githooks/pre-commit");
    std::fs::write(&shim, standard_githooks::generate_shim("pre-commit")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&shim, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    let (code, hints) = doctor_hints(repo.path());

    assert_eq!(code, Some(1), "{hints:?}");
    assert_eq!(hints.len(), 1, "{hints:?}");
    let message = "cannot read .githooks/pre-commit.hooks: ";
    assert!(hints[0].starts_with(message), "{hints:?}");
}

/// A script of the user needs no `.hooks` file, and a disabled shim does not run.
#[test]
fn a_missing_hook_file_without_an_active_shim_is_not_reported() {
    let repo = configured_repo();
    let hooks = repo.path().join(".githooks");
    let shim = standard_githooks::generate_shim("pre-commit");
    std::fs::write(hooks.join("pre-commit.off"), shim).unwrap();
    std::fs::write(hooks.join("post-merge"), "#!/bin/sh\nexit 0\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let script = hooks.join("post-merge");
        std::fs::set_permissions(script, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    let (code, hints) = doctor_hints(repo.path());

    assert_eq!(code, Some(0), "{hints:?}");
}

#[cfg(unix)]
#[test]
fn a_hook_file_that_is_a_broken_link_is_reported() {
    for name in ["pre-commit", "post-bump", "bootstrap"] {
        let repo = configured_repo();
        let file = format!(".githooks/{name}.hooks");
        std::os::unix::fs::symlink("missing", repo.path().join(&file)).unwrap();

        let (code, hints) = doctor_hints(repo.path());

        assert_eq!(code, Some(1), "{name}: {hints:?}");
        assert_eq!(hints.len(), 1, "{name}: {hints:?}");
        let message = format!("cannot read {file}: ");
        assert!(hints[0].starts_with(&message), "{hints:?}");
    }
}

/// Git runs a hook only if there is a shim.
#[test]
fn a_hook_with_commands_but_without_a_shim_is_reported() {
    let cases = [
        ("pre-commit", "! exit 1\n", None, true),
        ("pre-commit", "! exit 1\n", Some("pre-commit.off"), false),
        ("pre-commit", "# no command\n", None, false),
        ("post-bump", "! exit 1\n", None, false),
    ];
    for (name, content, shim, is_reported) in cases {
        let repo = configured_repo();
        let hooks = repo.path().join(".githooks");
        std::fs::write(hooks.join(format!("{name}.hooks")), content).unwrap();
        if let Some(shim) = shim {
            std::fs::write(hooks.join(shim), "").unwrap();
        }

        let (code, hints) = doctor_hints(repo.path());

        assert_eq!(code, Some(i32::from(is_reported)), "{name}: {hints:?}");
        let expected = "pre-commit.hooks has commands, but Git does not run them \
                        — run 'git std init'";
        let expected = if is_reported { vec![expected] } else { vec![] };
        assert_eq!(hints, expected, "{name}, {shim:?}");
    }
}
