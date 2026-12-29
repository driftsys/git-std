//! Low-level helpers for running `git` as a subprocess.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

/// Error returned by git CLI operations.
#[derive(Debug)]
pub struct GitError {
    pub message: String,
}

impl std::fmt::Display for GitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for GitError {}

fn not_run(error: std::io::Error) -> GitError {
    GitError {
        message: format!("failed to run git: {error}"),
    }
}

/// Run a git command in `dir`, returning stdout without the line ends after it.
pub fn git(dir: &Path, args: &[&str]) -> Result<String, GitError> {
    let output = Command::new("git").current_dir(dir).args(args).output();
    stdout(output.map_err(not_run)?)
}

/// Like [`git`], with `input` on standard input. Only for a command that reads all of it
/// before it writes.
pub fn git_with_input(dir: &Path, args: &[&str], input: &str) -> Result<String, GitError> {
    let mut child = Command::new("git")
        .current_dir(dir)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(not_run)?;
    let mut stdin = child.stdin.take().expect("standard input is a pipe");
    let written = stdin.write_all(input.as_bytes());
    drop(stdin);
    let text = stdout(child.wait_with_output().map_err(not_run)?)?;
    // If Git ends early, its own message says more.
    written.map_err(not_run)?;
    Ok(text)
}

/// Read raw commit objects while feeding IDs so neither pipe can fill and block Git.
pub(super) fn git_batch(dir: &Path, ids: &str) -> Result<Vec<u8>, GitError> {
    let mut child = Command::new("git")
        .current_dir(dir)
        .args(["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(not_run)?;
    let mut stdin = child.stdin.take().expect("standard input is a pipe");
    std::thread::scope(|scope| {
        let writer = scope.spawn(move || stdin.write_all(ids.as_bytes()));
        let bytes = checked_stdout(child.wait_with_output().map_err(not_run)?)?;
        writer
            .join()
            .expect("batch writer panicked")
            .map_err(not_run)?;
        Ok(bytes)
    })
}

fn checked_stdout(output: Output) -> Result<Vec<u8>, GitError> {
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(GitError {
            message: stderr.trim().to_string(),
        });
    }
    Ok(output.stdout)
}

fn stdout(output: Output) -> Result<String, GitError> {
    Ok(String::from_utf8_lossy(&checked_stdout(output)?)
        .trim_end_matches(['\r', '\n'])
        .to_string())
}

/// Run a git command in `dir`, returning only success/failure.
pub fn git_ok(dir: &Path, args: &[&str]) -> Result<(), GitError> {
    let output = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .map_err(|e| GitError {
            message: format!("failed to run git: {e}"),
        })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(GitError {
            message: stderr.trim().to_string(),
        });
    }
    Ok(())
}

/// Run a git command in `dir`, returning `true` if it exits successfully.
pub fn git_success(dir: &Path, args: &[&str]) -> Result<bool, GitError> {
    let output = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .map_err(|e| GitError {
            message: format!("failed to run git: {e}"),
        })?;
    Ok(output.status.success())
}
