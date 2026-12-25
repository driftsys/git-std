//! In a hook of a linked worktree, Git sets `GIT_DIR` without `GIT_WORK_TREE`. A
//! command in a subdirectory then still finds the root of the work tree.

use std::path::{Path, PathBuf};
use std::process::Output;

const GIT_ENVIRONMENT: [(&str, &str); 2] = [
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
];

fn git(dir: &Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .args(args)
        .envs(GIT_ENVIRONMENT)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap().trim().to_string()
}

/// A linked worktree whose configuration accepts only the type `zzz`.
struct Linked {
    _parent: tempfile::TempDir,
    root: PathBuf,
    git_dir: String,
}

fn linked_worktree() -> Linked {
    let parent = tempfile::tempdir().unwrap();
    let main = parent.path().join("main");
    let root = parent.path().join("linked");
    std::fs::create_dir_all(main.join("sub")).unwrap();
    std::fs::write(main.join("sub/file"), "").unwrap();
    std::fs::write(
        main.join(".git-std.toml"),
        "types = [\"zzz\"]\nstrict = true\n",
    )
    .unwrap();
    git(&main, &["init", "-q", "-b", "main"]);
    git(&main, &["config", "user.name", "Test"]);
    git(&main, &["config", "user.email", "test@example.com"]);
    git(&main, &["add", "."]);
    git(&main, &["commit", "-q", "-m", "zzz: start"]);
    git(&main, &["worktree", "add", "-q", root.to_str().unwrap()]);
    let git_dir = git(&root, &["rev-parse", "--absolute-git-dir"]);
    Linked {
        _parent: parent,
        root,
        git_dir,
    }
}

fn lint(dir: &Path, environment: &[(&str, &str)]) -> Output {
    assert_cmd::Command::cargo_bin("git-std")
        .unwrap()
        .args(["lint", "feat: x"])
        .envs(GIT_ENVIRONMENT)
        .envs(environment.iter().copied())
        .env("GIT_STD_NO_UPDATE_CHECK", "1")
        .current_dir(dir)
        .output()
        .unwrap()
}

#[test]
fn a_subdirectory_uses_the_configuration_of_the_root() {
    let linked = linked_worktree();
    let sub = linked.root.join("sub");
    let hook = [("GIT_DIR", linked.git_dir.as_str())];
    for environment in [&[][..], &hook] {
        let output = lint(&sub, environment);
        assert_eq!(output.status.code(), Some(1), "{environment:?}: {output:?}");
    }
    // As with `worktree.useRelativePaths`.
    let relative = "gitdir: ../main/.git/worktrees/linked\n";
    std::fs::write(linked.root.join(".git"), relative).unwrap();
    let output = lint(&sub, &hook);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
}

#[test]
fn a_subdirectory_stages_paths_relative_to_the_root() {
    let linked = linked_worktree();
    std::fs::write(linked.root.join("sub/file"), "changed").unwrap();
    let output = assert_cmd::Command::cargo_bin("git-std")
        .unwrap()
        .args(["commit", "--type", "zzz", "-m", "change", "--all"])
        .envs(GIT_ENVIRONMENT)
        .env("GIT_DIR", &linked.git_dir)
        .env("GIT_STD_NO_UPDATE_CHECK", "1")
        .current_dir(linked.root.join("sub"))
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let changed = git(
        &linked.root,
        &["show", "--name-status", "--format=", "HEAD"],
    );
    assert_eq!(changed, "M\tsub/file");
}

#[test]
fn a_repository_with_a_separate_git_dir_works_too() {
    let parent = tempfile::tempdir().unwrap();
    let root = parent.path().join("root");
    let sub = root.join("sub");
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::write(
        root.join(".git-std.toml"),
        "types = [\"zzz\"]\nstrict = true\n",
    )
    .unwrap();
    git(&root, &["init", "-q", "--separate-git-dir", "../data"]);
    let git_dir = git(&root, &["rev-parse", "--absolute-git-dir"]);
    let output = lint(&sub, &[("GIT_DIR", &git_dir)]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
}

/// The configuration of the linked worktree does not apply in these cases, and
/// there is none in the current directory.
#[test]
fn another_git_dir_or_work_tree_is_not_changed() {
    let linked = linked_worktree();
    let sub = linked.root.join("sub");
    let bare = linked.root.join("dotfiles.git");
    git(&linked.root, &["init", "-q", "--bare", "dotfiles.git"]);
    git(&linked.root, &["init", "-q", "nested"]);
    let nested = linked.root.join("nested");
    std::fs::create_dir(nested.join("sub")).unwrap();
    let nested_sub = nested.join("sub");
    let outside = tempfile::tempdir().unwrap();
    let main_sub = linked.root.with_file_name("main").join("sub");
    let git_dir = linked.git_dir.as_str();
    for (dir, environment) in [
        (sub.as_path(), vec![("GIT_DIR", bare.to_str().unwrap())]),
        (
            sub.as_path(),
            vec![("GIT_DIR", git_dir), ("GIT_WORK_TREE", ".")],
        ),
        (outside.path(), vec![("GIT_DIR", git_dir)]),
        (main_sub.as_path(), vec![("GIT_DIR", git_dir)]),
        (nested.as_path(), vec![("GIT_DIR", git_dir)]),
        (nested_sub.as_path(), vec![("GIT_DIR", git_dir)]),
    ] {
        let output = lint(dir, &environment);
        assert_eq!(output.status.code(), Some(0), "{environment:?}: {output:?}");
    }
}

/// `GIT_DIR` names the outer repository, but the directory is in the nested one.
#[test]
fn the_configuration_of_a_nested_repository_does_not_apply() {
    let linked = linked_worktree();
    git(&linked.root, &["init", "-q", "nested"]);
    let nested = linked.root.join("nested");
    let config = "types = [\"zzz\"]\nstrict = true\n";
    std::fs::write(nested.join(".git-std.toml"), config).unwrap();
    std::fs::create_dir(nested.join("sub")).unwrap();
    let output = lint(&nested.join("sub"), &[("GIT_DIR", &linked.git_dir)]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
}

/// Git can refuse a repository that it finds itself, but not one in `GIT_DIR`.
#[test]
fn git_dir_stays_if_git_refuses_the_repository_without_it() {
    let parent = tempfile::tempdir().unwrap();
    let root = parent.path();
    git(root, &["init", "-q", "--bare", ".bare"]);
    std::fs::write(root.join(".git"), "gitdir: ./.bare\n").unwrap();
    let bare = root.join(".bare");
    git(&bare, &["config", "user.name", "Test"]);
    git(&bare, &["config", "user.email", "test@example.com"]);
    let tree = git(&bare, &["mktree"]);
    let commit = git(&bare, &["commit-tree", &tree, "-m", "feat: start"]);
    git(&bare, &["tag", "v1.2.3", &commit]);
    git(&bare, &["update-ref", "HEAD", &commit]);
    let config = parent.path().join("config");
    std::fs::write(&config, "[safe]\n\tbareRepository = explicit\n").unwrap();
    let output = assert_cmd::Command::cargo_bin("git-std")
        .unwrap()
        .arg("version")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", &config)
        .env("GIT_DIR", ".")
        .env_remove("GIT_WORK_TREE")
        .current_dir(&bare)
        .output()
        .unwrap();
    assert_eq!(output.stdout, b"1.2.3\n", "{output:?}");
}

/// Git finds the repository only with `GIT_DIR` if it must not look in the root.
#[test]
fn git_dir_stays_if_the_search_for_the_repository_is_limited() {
    let linked = linked_worktree();
    git(&linked.root, &["tag", "v1.2.3"]);
    let output = assert_cmd::Command::cargo_bin("git-std")
        .unwrap()
        .arg("version")
        .envs(GIT_ENVIRONMENT)
        .env("GIT_DIR", &linked.git_dir)
        .env("GIT_CEILING_DIRECTORIES", &linked.root)
        .env_remove("GIT_WORK_TREE")
        .current_dir(linked.root.join("sub"))
        .output()
        .unwrap();
    assert_eq!(output.stdout, b"1.2.3\n", "{output:?}");
}

/// A hook command can use `$GIT_DIR` at the root. In a subdirectory, Git would take
/// that directory as the root of the work tree.
#[cfg(unix)]
#[test]
fn a_hook_command_gets_the_variables_that_git_set() {
    let linked = linked_worktree();
    std::fs::create_dir(linked.root.join(".githooks")).unwrap();
    std::fs::write(
        linked.root.join(".githooks/post-merge.hooks"),
        "echo \"${GIT_DIR-unset} ${GIT_WORK_TREE-unset}\" > \"$RESULT\"\n",
    )
    .unwrap();
    for (dir, git_dir) in [("", linked.git_dir.as_str()), ("sub", "unset")] {
        let result = linked.root.join("result");
        let output = assert_cmd::Command::cargo_bin("git-std")
            .unwrap()
            .args(["hook", "run", "post-merge"])
            .envs(GIT_ENVIRONMENT)
            .env("GIT_DIR", &linked.git_dir)
            .env("RESULT", &result)
            .env_remove("GIT_STD_SKIP_HOOKS")
            .current_dir(linked.root.join(dir))
            .output()
            .unwrap();
        assert!(output.status.success(), "{dir}: {output:?}");
        assert_eq!(
            std::fs::read_to_string(&result).unwrap(),
            format!("{git_dir} unset\n"),
            "{dir}"
        );
        std::fs::remove_file(result).unwrap();
    }
}

/// The index would lose all files that are not below the subdirectory.
#[test]
fn a_hook_command_in_a_subdirectory_stages_the_files_of_the_root() {
    let linked = linked_worktree();
    std::fs::create_dir(linked.root.join(".githooks")).unwrap();
    std::fs::write(
        linked.root.join(".githooks/post-merge.hooks"),
        "git add -u\n",
    )
    .unwrap();
    std::fs::write(linked.root.join("sub/file"), "changed").unwrap();
    let output = assert_cmd::Command::cargo_bin("git-std")
        .unwrap()
        .args(["hook", "run", "post-merge"])
        .envs(GIT_ENVIRONMENT)
        .env("GIT_DIR", &linked.git_dir)
        .env_remove("GIT_STD_SKIP_HOOKS")
        .current_dir(linked.root.join("sub"))
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let staged = git(&linked.root, &["diff", "--cached", "--name-status"]);
    assert_eq!(staged, "M\tsub/file");
}
