//! Give Git a long list of paths on standard input (#641).
//!
//! The operating system limits the length of the arguments of a command. A
//! staged deletion of a large directory has more paths than a command line
//! can hold, and Git fails with "Argument list too long". Git reads the same
//! paths from standard input without that limit.

use std::io::{self, ErrorKind, Write};
use std::path::Path;
use std::process::{Command, ExitStatus, Stdio};

/// Run `command` in `root` and write `paths` to its standard input, each one
/// followed by a NUL byte. The command must read NUL-terminated paths from
/// standard input.
///
/// Returns the exit status of the command. A command that exits before it has
/// read every path closes the pipe; that is not an error here, because the
/// exit status reports the failure.
pub(super) fn run_with_paths(
    mut command: Command,
    root: &Path,
    paths: &[String],
) -> io::Result<ExitStatus> {
    let mut child = command.current_dir(root).stdin(Stdio::piped()).spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        for path in paths {
            let written = stdin
                .write_all(path.as_bytes())
                .and_then(|()| stdin.write_all(&[0]));
            match written {
                Err(error) if error.kind() == ErrorKind::BrokenPipe => break,
                Err(error) => {
                    // Close the pipe and reap the child before reporting.
                    drop(stdin);
                    child.wait()?;
                    return Err(error);
                }
                Ok(()) => {}
            }
        }
    }
    child.wait()
}

#[cfg(all(test, unix))]
mod tests {
    use std::path::Path;
    use std::process::Command;

    use super::run_with_paths;

    #[test]
    fn run_with_paths_returns_the_exit_status_of_the_command() {
        let paths = ["a.txt".to_string()];

        let success = run_with_paths(Command::new("true"), Path::new("."), &paths).unwrap();
        let failure = run_with_paths(Command::new("false"), Path::new("."), &paths).unwrap();

        assert!(success.success());
        assert!(!failure.success());
    }

    /// `true` exits without reading its input, so the pipe closes while the
    /// paths are still being written. That is not an error here.
    #[test]
    fn run_with_paths_accepts_a_command_that_exits_before_reading_every_path() {
        let paths: Vec<String> = (0..100_000).map(|index| format!("{index:0>100}")).collect();

        let status = run_with_paths(Command::new("true"), Path::new("."), &paths).unwrap();

        assert!(status.success());
    }

    #[test]
    fn run_with_paths_writes_every_path_with_a_nul_terminator() {
        let dir = tempfile::tempdir().unwrap();
        let mut command = Command::new("sh");
        command.args(["-c", "tr '\\0' '\\n' > out.txt"]);
        let paths = ["a b.txt".to_string(), "dir/c.txt".to_string()];

        let status = run_with_paths(command, dir.path(), &paths).unwrap();

        assert!(status.success());
        assert_eq!(
            std::fs::read_to_string(dir.path().join("out.txt")).unwrap(),
            "a b.txt\ndir/c.txt\n"
        );
    }
}
