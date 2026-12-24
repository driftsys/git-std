//! The interactive questions of `git std commit` use the configuration in the
//! root of the work tree, also in a subdirectory.
#![cfg(unix)]

use std::fs::File;
use std::io::{ErrorKind, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// Start `git std commit --dry-run` in `dir` with a terminal. Returns the
/// process and the other end of the terminal.
fn start_commit(dir: &Path) -> (Child, File) {
    let mut master = -1;
    let mut slave = -1;
    // SAFETY: openpty initializes two owned descriptors on success.
    let result = unsafe {
        libc::openpty(
            &mut master,
            &mut slave,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    assert_eq!(result, 0, "openpty: {}", std::io::Error::last_os_error());
    // SAFETY: the successful openpty call returned these valid descriptors.
    let (master, slave) = unsafe { (File::from_raw_fd(master), File::from_raw_fd(slave)) };
    // SAFETY: master is a valid descriptor owned by this function.
    let flags = unsafe { libc::fcntl(master.as_raw_fd(), libc::F_GETFL) };
    assert_ne!(flags, -1);
    // SAFETY: as above.
    let result =
        unsafe { libc::fcntl(master.as_raw_fd(), libc::F_SETFL, flags | libc::O_NONBLOCK) };
    assert_ne!(result, -1);

    let binary = assert_cmd::Command::cargo_bin("git-std").unwrap();
    let child = Command::new(binary.get_program())
        .args(["commit", "--dry-run", "-m", "change"])
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        // With a terminal, git-std would ask GitHub for a new version.
        .env("GIT_STD_NO_UPDATE_CHECK", "1")
        .current_dir(dir)
        .stdin(Stdio::from(slave.try_clone().unwrap()))
        .stdout(Stdio::from(slave.try_clone().unwrap()))
        .stderr(Stdio::from(slave))
        .spawn()
        .unwrap();
    (child, master)
}

/// Read from the terminal until `expected` appears.
fn read_until(terminal: &mut File, expected: &str) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut transcript = Vec::new();
    loop {
        let mut chunk = [0; 1024];
        match terminal.read(&mut chunk) {
            Ok(n) => transcript.extend_from_slice(&chunk[..n]),
            Err(error) if error.kind() == ErrorKind::WouldBlock => {}
            Err(error) => return Err(format!("terminal read: {error}")),
        }
        let text = String::from_utf8_lossy(&transcript);
        if text.contains(expected) {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!("no '{expected}' in: {text}"));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn commit_offers_the_types_and_scopes_of_the_project_in_a_subdirectory() {
    let repo = tempfile::tempdir().unwrap();
    let root = repo.path();
    let status = Command::new("git").args(["init", "-q"]).arg(root).status();
    assert!(status.unwrap().success());
    std::fs::create_dir_all(root.join("crates/api")).unwrap();
    std::fs::create_dir_all(root.join("sub")).unwrap();
    std::fs::write(root.join("crates/api/Cargo.toml"), "[package]\n").unwrap();
    let config = "types = [\"custom\"]\nscopes = \"auto\"\n";
    std::fs::write(root.join(".git-std.toml"), config).unwrap();

    let (mut child, mut terminal) = start_commit(&root.join("sub"));
    let result = read_until(&mut terminal, "custom").and_then(|()| {
        let answer = terminal.write_all(b"\r");
        answer.map_err(|error| format!("terminal write: {error}"))?;
        read_until(&mut terminal, "api")
    });

    // The remaining questions do not use the configuration.
    child.kill().unwrap();
    drop(terminal);
    child.wait().unwrap();
    assert_eq!(result, Ok(()));
}
