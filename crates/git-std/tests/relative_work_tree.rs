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

/// Run `git std <args>` in `sub` of each work tree with a relative `GIT_WORK_TREE`:
/// with an absolute, a relative and no `GIT_DIR`, as variables and as options of
/// Git. `check` gets the root of the work tree.
fn for_each_environment(args: &[&str], check: impl Fn(&Path)) {
    for (name, relative) in WORK_TREES {
        for form in ["absolute", "relative", "none"] {
            for has_options in [true, false] {
                let project = Project::new();
                let root = project.root(name);
                let sub = root.join("sub");
                let git_dir = match form {
                    "absolute" => Some(sub.join(relative)),
                    "relative" => Some(PathBuf::from(relative)),
                    _ => None,
                };
                let mut run = if has_options {
                    let mut run = command("git", project.parent.path());
                    run.arg("-C").arg(&sub).args(["--work-tree", ".."]);
                    if let Some(git_dir) = git_dir {
                        run.arg("--git-dir").arg(git_dir);
                    }
                    run.arg("std");
                    run
                } else {
                    let mut run = command(env!("CARGO_BIN_EXE_git-std"), &sub);
                    run.env("GIT_WORK_TREE", "..");
                    if let Some(git_dir) = git_dir {
                        run.env("GIT_DIR", git_dir);
                    }
                    run
                };
                text(run.args(args).output().unwrap());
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

/// Git starts a hook in the root with `GIT_WORK_TREE=.`. A hook command that changes
/// into another repository must not get the absolute path of the outer one.
#[cfg(unix)]
#[test]
fn a_hook_command_in_a_nested_repository_does_not_change_the_outer_one() {
    use std::os::unix::fs::PermissionsExt;

    let project = Project::new();
    let app = project.root("app");
    let nested = app.join("vendor/lib");
    fs::create_dir_all(&nested).unwrap();
    git(&nested, &["init", "-q"]);
    git(&nested, &["config", "user.name", "Test"]);
    git(&nested, &["config", "user.email", "test@example.com"]);
    fs::write(nested.join("file"), "nested\n").unwrap();
    git(&nested, &["add", "."]);
    git(&nested, &["commit", "-qm", "chore: start"]);

    fs::create_dir(app.join(".githooks")).unwrap();
    let shim = app.join(".githooks/post-commit");
    let command = "exec git std hook run post-commit -- \"$@\"";
    fs::write(&shim, format!("#!/bin/sh\n{command}\n")).unwrap();
    fs::set_permissions(&shim, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(
        app.join(".githooks/post-commit.hooks"),
        "! cd vendor/lib && git reset -q --hard\n",
    )
    .unwrap();
    fs::write(app.join(".gitignore"), "vendor/\n").unwrap();
    git(&app, &["config", "core.hooksPath", ".githooks"]);
    fs::write(app.join("sub/file"), "edit\n").unwrap();
    fs::write(nested.join("file"), "edit\n").unwrap();

    let commit = ["commit", "-q", "--allow-empty", "-m", "fix: a"];
    git(&app, &[&["--work-tree=."][..], &commit].concat());

    let outer = fs::read_to_string(app.join("sub/file")).unwrap();
    assert_eq!(outer, "edit\n", "the edit in the outer repository is lost");
    let nested = fs::read_to_string(nested.join("file")).unwrap();
    assert_eq!(nested, "nested\n");
}

/// In the root, a hook command gets the values from Git. In another directory, it
/// gets absolute ones.
#[cfg(unix)]
#[test]
fn a_hook_command_gets_the_variables_that_name_the_root() {
    let project = Project::new();
    let app = project.root("app");
    fs::create_dir(app.join(".githooks")).unwrap();
    let print = "! printf '%s\\n' \"$GIT_DIR\" \"$GIT_WORK_TREE\" \"$GIT_INDEX_FILE\" \
                 > \"$RESULT\"\n";
    fs::write(app.join(".githooks/pre-commit.hooks"), print).unwrap();
    let result = project.root("result");
    let run = |dir: &Path, git_dir: &str, work_tree: &str| {
        let mut hook = command(env!("CARGO_BIN_EXE_git-std"), dir);
        hook.args(["hook", "run", "pre-commit"])
            .env("RESULT", &result)
            .env("GIT_DIR", git_dir)
            .env("GIT_WORK_TREE", work_tree)
            .env("GIT_INDEX_FILE", ".git/index");
        text(hook.output().unwrap());
        fs::read_to_string(&result).unwrap()
    };

    assert_eq!(run(&app, ".git", "."), ".git\n.\n.git/index\n");

    let values = run(&app.join("sub"), "../.git", "..");
    let values: Vec<&str> = values.lines().collect();
    for (value, expected) in [(values[0], app.join(".git")), (values[1], app.clone())] {
        assert!(Path::new(value).is_absolute(), "{value}");
        let value = Path::new(value).canonicalize().unwrap();
        assert_eq!(value, expected.canonicalize().unwrap());
    }
    assert_eq!(values[2], ".git/index");
}
