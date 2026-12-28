//! Shared helper for running ecosystem CLI tools.

use std::path::Path;
use std::process::{Command, ExitStatus};

/// Run an external tool in `root`.
///
/// Returns `Err` if the binary is not found on PATH (spawn failure).
/// Returns `Ok(status)` otherwise — the caller decides how to interpret
/// the exit code.
///
/// stdout and stderr are captured and suppressed — tool output must not
/// bleed into git-std's own output.
pub fn run_tool(root: &Path, tool: &str, args: &[&str]) -> std::io::Result<ExitStatus> {
    Command::new(tool)
        .args(args)
        .current_dir(root)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
}

/// Run an external tool in `root`, and return its standard output.
///
/// Returns `Err` if the binary is not found on PATH (spawn failure). The exit
/// code is not checked. stderr is suppressed. The tool gets `NO_COLOR=1`, so
/// that its answer has no colour codes.
pub fn tool_output(root: &Path, tool: &str, args: &[&str]) -> std::io::Result<String> {
    let output = Command::new(tool)
        .args(args)
        .current_dir(root)
        .env("NO_COLOR", "1")
        .stderr(std::process::Stdio::null())
        .output()?;
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}
