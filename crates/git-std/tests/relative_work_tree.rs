//! A relative `GIT_WORK_TREE` and `GIT_DIR` count from the directory in which
//! git-std starts, not from the root, where it runs its Git commands (#796).

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A command without the `GIT_*` variables of the caller, with git-std in `PATH`.
fn command(program: impl AsRef<OsStr>, dir: &Path) -> Command {
    let mut command = Command::new(program);
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with("GIT_") {
            command.env_remove(name);
        }
    }
    let binary = Path::new(env!("CARGO_BIN_EXE_git-std"));
    let mut path = vec![binary.parent().unwrap().to_owned()];
    path.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));
    command
        .current_dir(dir)
        .env("PATH", std::env::join_paths(path).unwrap())
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_COUNT", "1")
        .env("GIT_CONFIG_KEY_0", "core.excludesFile")
        .env("GIT_CONFIG_VALUE_0", "/dev/null")
        .env("GIT_STD_HOOKS_ENABLE", "none")
        .env("GIT_STD_NO_UPDATE_CHECK", "1");
    command
}

fn text(output: Output) -> String {
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

fn git(dir: &Path, args: &[&str]) -> String {
    text(command("git", dir).args(args).output().unwrap())
}

/// The repository `app` at version 1.0.0 with one new commit, and its linked
/// worktree `linked`. Both have the directory `sub`.
struct Project {
    parent: tempfile::TempDir,
}

impl Project {
    fn new() -> Self {
        let parent = tempfile::tempdir().unwrap();
        let project = Self { parent };
        let app = project.root("app");
        fs::create_dir_all(app.join("sub")).unwrap();
        fs::write(app.join("sub/file"), "x\n").unwrap();
        fs::write(app.join("VERSION"), "1.0.0\n").unwrap();
        git(&app, &["init", "-q"]);
        git(&app, &["config", "user.name", "Test"]);
        git(&app, &["config", "user.email", "test@example.com"]);
        git(&app, &["add", "."]);
        git(&app, &["commit", "-qm", "chore: start"]);
        git(&app, &["tag", "v1.0.0"]);
        git(&app, &["commit", "-qm", "feat: add", "--allow-empty"]);
        git(&app, &["worktree", "add", "-q", "../linked"]);
        project
    }

    fn root(&self, name: &str) -> PathBuf {
        self.parent.path().join(name)
    }
}

/// The root of each work tree, with a relative path of its Git directory from `sub`.
const WORK_TREES: [(&str, &str); 2] = [
    ("app", "../.git"),
    ("linked", "../../app/.git/worktrees/linked"),
];

/// Run `git std <args>` in `sub` of each work tree, in each way to give Git the
/// relative paths. `check` gets the root of the work tree.
fn for_each_environment(args: &[&str], check: impl Fn(&Path)) {
    for (name, relative) in WORK_TREES {
        for is_absolute in [true, false] {
            for has_options in [true, false] {
                let project = Project::new();
                let root = project.root(name);
                let sub = root.join("sub");
                let absolute = sub.join(relative);
                let git_dir = if is_absolute {
                    absolute.to_str().unwrap()
                } else {
                    relative
                };
                let output = if has_options {
                    command("git", project.parent.path())
                        .args(["-C", sub.to_str().unwrap()])
                        .args(["--git-dir", git_dir, "--work-tree", "..", "std"])
                        .args(args)
                        .output()
                } else {
                    command(env!("CARGO_BIN_EXE_git-std"), &sub)
                        .env("GIT_DIR", git_dir)
                        .env("GIT_WORK_TREE", "..")
                        .args(args)
                        .output()
                };
                text(output.unwrap());
                check(&root);
            }
        }
    }
}

#[test]
fn a_bump_commits_paths_relative_to_the_root() {
    for_each_environment(&["bump", "--yes"], |root| {
        let files = git(root, &["ls-tree", "-r", "--name-only", "HEAD"]);
        assert_eq!(files, "CHANGELOG.md\nVERSION\nsub/file\n");
        assert_eq!(git(root, &["show", "HEAD:VERSION"]), "1.1.0\n");
        assert_eq!(git(root, &["status", "--porcelain"]), "");
    });
}

#[test]
fn init_stages_paths_relative_to_the_root() {
    for_each_environment(&["init"], |root| {
        let files = git(root, &["diff", "--cached", "--name-only"]);
        assert!(files.contains(".githooks/pre-commit.hooks\n"), "{files}");
        assert!(files.starts_with(".git-std.toml\n.githooks/"), "{files}");
        let others = git(root, &["ls-files", "--others", "--modified"]);
        assert_eq!(others, "");
    });
}

/// Git starts the hook in the root, with `GIT_WORK_TREE=.`, so this also works
/// without the resolution of #796. The test guards it.
#[cfg(unix)]
#[test]
fn a_command_in_a_hook_finds_the_root() {
    use std::os::unix::fs::PermissionsExt;

    let project = Project::new();
    let app = project.root("app");
    let sub = app.join("sub");
    let hook = app.join(".git/hooks/post-commit");
    fs::create_dir_all(hook.parent().unwrap()).unwrap();
    let script = "#!/bin/sh\n[ -f CHANGELOG.md ] || git std bump --yes\n";
    fs::write(&hook, script).unwrap();
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();

    let options = ["--git-dir", "../.git", "--work-tree", ".."];
    let commit = ["commit", "-qm", "fix: change", "--allow-empty"];
    git(&sub, &[&options[..], &commit].concat());

    let files = git(&app, &["ls-tree", "-r", "--name-only", "HEAD"]);
    assert_eq!(files, "CHANGELOG.md\nVERSION\nsub/file\n");
}

/// Only `GIT_WORK_TREE` and the `GIT_DIR` next to it become absolute.
#[test]
fn the_other_variables_of_a_hook_command_stay_relative() {
    let project = Project::new();
    let app = project.root("app");
    fs::create_dir(app.join(".githooks")).unwrap();
    let print = "! echo \"${GIT_DIR-unset} ${GIT_WORK_TREE-unset} ${GIT_INDEX_FILE-unset}\" \
                 > result\n";
    fs::write(app.join(".githooks/pre-commit.hooks"), print).unwrap();

    for has_work_tree in [true, false] {
        let mut hook = command(env!("CARGO_BIN_EXE_git-std"), &app);
        hook.args(["hook", "run", "pre-commit"])
            .env("GIT_DIR", ".git")
            .env("GIT_INDEX_FILE", ".git/index");
        if has_work_tree {
            hook.env("GIT_WORK_TREE", ".");
        }
        text(hook.output().unwrap());

        let result = fs::read_to_string(app.join("result")).unwrap();
        if has_work_tree {
            assert!(result.ends_with(" .git/index\n"), "{result}");
            assert!(!result.starts_with(".git "), "{result}");
        } else {
            assert_eq!(result, ".git unset .git/index\n");
        }
    }
}
