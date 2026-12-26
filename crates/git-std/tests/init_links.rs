//! `git std init` never writes through a link (#793, #795).
#![cfg(unix)]

mod init_support;

use std::os::unix::fs::symlink;
use std::path::Path;

use init_support::{MARKER, git, init, read, repository, write};

/// The files, other than the shims, that `init` writes as a whole.
const WRITTEN: [&str; 5] = [
    ".git-std.toml",
    "bootstrap",
    ".githooks/bootstrap.hooks",
    ".githooks/pre-commit.hooks",
    ".githooks/post-bump.hooks",
];

/// Make each of the written files a link to a file of its own in `shared/`.
fn link_all(root: &Path, has_targets: bool) {
    std::fs::create_dir_all(root.join(".githooks")).unwrap();
    std::fs::create_dir_all(root.join("shared")).unwrap();
    for name in WRITTEN {
        let file = Path::new(name).file_name().unwrap().to_str().unwrap();
        if has_targets {
            write(root, &format!("shared/{file}"), "# Shared.\n");
        }
        let up = if name.contains('/') { "../" } else { "" };
        symlink(format!("{up}shared/{file}"), root.join(name)).unwrap();
    }
}

fn assert_targets(root: &Path, has_targets: bool) {
    for entry in std::fs::read_dir(root.join("shared")).unwrap() {
        let path = entry.unwrap().path();
        assert!(has_targets, "{path:?} was created");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "# Shared.\n");
    }
}

#[test]
fn force_replaces_each_link_and_not_its_target() {
    for has_targets in [true, false] {
        let repo = repository(&[]);
        let root = repo.path();
        link_all(root, has_targets);

        let (code, messages) = init(root, "none", &["--force"]);

        assert_eq!(code, 0, "{messages}");
        assert_targets(root, has_targets);
        for name in WRITTEN {
            assert!(!root.join(name).is_symlink(), "{name}");
            assert_ne!(read(root, name), "# Shared.\n", "{name}");
            let warning = format!("warning: replaced {name}, which was a link\n");
            assert!(messages.contains(&warning), "{messages}");
        }
        assert!(messages.contains(".git-std.toml updated"), "{messages}");
        assert_eq!(git(root, &["diff", "--name-only"]), "");
    }
}

#[test]
fn each_link_stays_without_force() {
    for has_targets in [true, false] {
        let repo = repository(&[]);
        let root = repo.path();
        link_all(root, has_targets);
        if !has_targets {
            // This link stops `init`.
            std::fs::remove_file(root.join(".git-std.toml")).unwrap();
        }

        let (code, messages) = init(root, "none", &[]);

        assert_eq!(code, 0, "{messages}");
        assert_targets(root, has_targets);
        for name in &WRITTEN[1..] {
            assert!(root.join(name).is_symlink(), "{name}");
        }
    }
}

#[test]
fn a_linked_document_is_neither_changed_nor_staged() {
    let repo = repository(&[("CLAUDE.md", "# Rules\n"), ("README.md", "# A\n")]);
    let root = repo.path();
    symlink("CLAUDE.md", root.join("AGENTS.md")).unwrap();
    git(root, &["add", "AGENTS.md"]);
    git(root, &["commit", "-qm", "docs: add a link"]);

    let (code, messages) = init(root, "none", &[]);

    assert_eq!(code, 0, "{messages}");
    assert_eq!(read(root, "CLAUDE.md"), "# Rules\n");
    assert!(root.join("AGENTS.md").is_symlink());
    assert!(read(root, "README.md").contains(MARKER));
    git(root, &["commit", "-qm", "chore: set up"]);
    assert_eq!(git(root, &["status", "--porcelain"]), "");
}

#[test]
fn a_linked_document_without_a_target_is_ignored() {
    let repo = repository(&[]);
    let root = repo.path();
    symlink("missing.md", root.join("README.md")).unwrap();

    let (code, messages) = init(root, "none", &[]);

    assert_eq!(code, 0, "{messages}");
    assert!(!root.join("missing.md").exists());
}

/// Git cannot stage a file behind a link, so `init` says so and goes on.
#[test]
fn a_linked_hooks_directory_works_as_before() {
    let repo = repository(&[("shared/hooks/pre-push", "#!/bin/sh\nexit 0\n")]);
    let root = repo.path();
    symlink("shared/hooks", root.join(".githooks")).unwrap();

    for args in [&[][..], &["--force"]] {
        let (code, messages) = init(root, "pre-commit", args);

        assert_eq!(code, 0, "{messages}");
        assert!(root.join(".githooks").is_symlink());
        assert!(root.join("shared/hooks/pre-commit").is_file());
        assert!(root.join("shared/hooks/pre-commit.hooks").is_file());
        assert!(
            messages.contains("files in .githooks not staged, because it is a link"),
            "{messages}"
        );
        let staged = git(root, &["diff", "--cached", "--name-only"]);
        assert_eq!(staged, ".git-std.toml\nbootstrap\n");
    }

    std::fs::remove_file(root.join(".git-std.toml")).unwrap();
    let (code, messages) = init(root, "none", &["--refresh"]);
    assert_eq!(code, 0, "{messages}");
    assert!(!messages.contains(".githooks"), "{messages}");
}

/// The hook is enabled, but each run of it fails until its commands can be read.
#[test]
fn a_hook_file_that_an_active_shim_cannot_read_is_named() {
    let repo = repository(&[]);
    let root = repo.path();
    std::fs::create_dir(root.join(".githooks")).unwrap();
    for hook in ["pre-commit", "pre-push"] {
        let link = root.join(format!(".githooks/{hook}.hooks"));
        symlink("../missing.hooks", link).unwrap();
    }

    // The second run does not change the shim.
    for _ in 0..2 {
        let (code, messages) = init(root, "pre-commit", &[]);

        assert_eq!(code, 0, "{messages}");
        assert!(root.join(".githooks/pre-commit").is_file());
        let warnings: Vec<&str> = messages
            .lines()
            .filter(|line| line.starts_with("warning: "))
            .collect();
        assert_eq!(warnings.len(), 1, "{messages}");
        let start = "warning: cannot read .githooks/pre-commit.hooks: ";
        assert!(warnings[0].starts_with(start), "{messages}");
        let effect = "the pre-commit hook fails until this file can be read";
        assert!(warnings[0].ends_with(effect), "{messages}");
    }
}
