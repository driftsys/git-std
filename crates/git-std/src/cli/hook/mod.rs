mod case_collision;
mod enable;
mod failure;
mod first_commit;
mod list;
mod merge_refs;
mod merge_state;
mod message_path;
mod output;
mod outside_changes;
mod path_input;
mod run;
mod script;
mod setup;
mod staged_deletion;
mod staged_names;
mod stash;
mod unstaged;
mod work_tree;

pub(crate) use enable::repair;
pub use enable::{disable, enable};
pub use list::list;
pub use run::run;
pub(crate) use script::{HookScript, ScriptKind};

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use standard_githooks::HookCommand;

use crate::{
    app::OutputFormat,
    contract::{Diagnostic, print_json_error},
};
use crate::{git, ui};

/// Bump lifecycle hooks, which `git std bump` runs without a shim.
pub(crate) const LIFECYCLE_HOOKS: &[&str] =
    &["pre-bump", "post-version", "post-changelog", "post-bump"];

/// `sh -c` with the environment that git-std got, with two exceptions. In a
/// subdirectory of a linked worktree, `GIT_DIR` can be removed (see
/// [`git::restore_git_dir`]). If git-std did not start in the root that
/// `GIT_WORK_TREE` names, this variable and `GIT_DIR` are absolute.
fn shell() -> Command {
    let mut command = Command::new("sh");
    git::restore_git_dir(&mut command);
    command.arg("-c");
    command
}

/// Execute a shell command via `sh -c`, passing extra positional args.
///
/// Returns the exit code, or `Some(127)` on spawn failure.
pub(crate) fn exec_sh(command: &str, args: &[impl AsRef<std::ffi::OsStr>]) -> Option<i32> {
    let status = shell().arg(command).arg("_").args(args).status();
    match status {
        Ok(s) => s.code(),
        Err(_) => Some(127),
    }
}

/// Execute a shell command with bytes supplied on standard input.
pub(crate) fn exec_sh_with_stdin(
    command: &str,
    args: &[impl AsRef<std::ffi::OsStr>],
    stdin: &[u8],
) -> Option<i32> {
    let mut child = match shell()
        .arg(command)
        .arg("_")
        .args(args)
        .stdin(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(_) => return Some(127),
    };
    let Some(mut pipe) = child.stdin.take() else {
        return Some(127);
    };
    let write_failed = pipe
        .write_all(stdin)
        .is_err_and(|error| error.kind() != std::io::ErrorKind::BrokenPipe);
    drop(pipe);
    let exit_code = child.wait().ok().and_then(|status| status.code());
    if write_failed { Some(127) } else { exit_code }
}

/// Execute a shell command via `sh -c`, capturing stdout+stderr.
///
/// Returns `(exit_code, combined_output)`.
pub(crate) fn exec_sh_capture(
    command: &str,
    args: &[impl AsRef<std::ffi::OsStr>],
) -> (Option<i32>, String) {
    let output = shell().arg(command).arg("_").args(args).output();
    match output {
        Ok(o) => {
            let mut combined = String::from_utf8_lossy(&o.stdout).into_owned();
            combined.push_str(&String::from_utf8_lossy(&o.stderr));
            (o.status.code(), combined.trim_end().to_string())
        }
        Err(_) => (Some(127), String::new()),
    }
}

/// Execute a shell command with bytes supplied on standard input, capturing output.
pub(crate) fn exec_sh_capture_with_stdin(
    command: &str,
    args: &[impl AsRef<std::ffi::OsStr>],
    stdin: &[u8],
) -> (Option<i32>, String) {
    let mut child = match shell()
        .arg(command)
        .arg("_")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(_) => return (Some(127), String::new()),
    };
    let Some(mut pipe) = child.stdin.take() else {
        return (Some(127), String::new());
    };
    let (output, write_failed) = std::thread::scope(|scope| {
        let writer = scope.spawn(move || {
            pipe.write_all(stdin)
                .is_err_and(|error| error.kind() != std::io::ErrorKind::BrokenPipe)
        });
        let output = child.wait_with_output();
        let write_failed = writer.join().unwrap_or(true);
        (output, write_failed)
    });
    match output {
        Ok(output) if !write_failed => {
            let mut combined = String::from_utf8_lossy(&output.stdout).into_owned();
            combined.push_str(&String::from_utf8_lossy(&output.stderr));
            (output.status.code(), combined.trim_end().to_string())
        }
        Ok(_) => (Some(127), String::new()),
        Err(_) => (Some(127), String::new()),
    }
}

/// Resolve the `.githooks/` directory from the repository root.
///
/// Returns the absolute path to `.githooks/` or prints an error and
/// returns `Err(1)` when not inside a git repository.
pub(super) fn hooks_dir() -> Result<PathBuf, i32> {
    let cwd = std::env::current_dir().unwrap_or_default();
    match git::workdir(&cwd) {
        Ok(root) => Ok(root.join(".githooks")),
        Err(_) => {
            ui::error("not inside a git repository");
            Err(1)
        }
    }
}

pub(super) fn hooks_dir_for(format: OutputFormat) -> Result<PathBuf, i32> {
    let cwd = std::env::current_dir().unwrap_or_default();
    match git::workdir(&cwd) {
        Ok(root) => Ok(root.join(".githooks")),
        Err(_) if format == OutputFormat::Json => Err(print_json_error(Diagnostic::operational(
            "GITSTD-GIT-OPERATION",
            "not inside a git repository",
        ))),
        Err(_) => {
            ui::error("not inside a git repository");
            Err(1)
        }
    }
}

/// Read and parse the `.githooks/<hook>.hooks` file.
///
/// Returns `Ok(commands)` on success, or `Err(exit_code)` if the file
/// cannot be read.
pub(super) fn read_and_parse_hooks(
    hooks_dir: &Path,
    hook_name: &str,
) -> Result<Vec<HookCommand>, i32> {
    let hooks_file = hooks_dir.join(format!("{hook_name}.hooks"));
    let content = match std::fs::read_to_string(&hooks_file) {
        Ok(c) => c,
        Err(e) => {
            ui::error(&format!("cannot read {}: {e}", hooks_file.display()));
            return Err(2);
        }
    };
    Ok(standard_githooks::parse(&content))
}

pub(super) fn read_and_parse_hooks_for(
    hooks_dir: &Path,
    hook_name: &str,
    format: OutputFormat,
) -> Result<Vec<HookCommand>, i32> {
    let hooks_file = hooks_dir.join(format!("{hook_name}.hooks"));
    match std::fs::read_to_string(&hooks_file) {
        Ok(content) => Ok(standard_githooks::parse(&content)),
        Err(error) if format == OutputFormat::Json => {
            Err(print_json_error(Diagnostic::operational(
                "GITSTD-IO-READ",
                format!("cannot read {}: {error}", hooks_file.display()),
            )))
        }
        Err(error) => {
            ui::error(&format!("cannot read {}: {error}", hooks_file.display()));
            Err(2)
        }
    }
}

/// Warn when the runner cannot read the commands of an active shim.
pub(crate) fn warn_if_unreadable(hooks_dir: &Path, hook_name: &str) {
    let name = format!("{hook_name}.hooks");
    if let Err(e) = std::fs::read_to_string(hooks_dir.join(&name)) {
        ui::warning(&format!(
            "cannot read .githooks/{name}: {e}: the {hook_name} hook fails until this file can be read"
        ));
    }
}
