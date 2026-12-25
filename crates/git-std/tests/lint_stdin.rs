use assert_cmd::Command;
use assert_cmd::assert::Assert;
use predicates::str::contains;

/// Run `git std lint -` with `input` on standard input, in a directory without a
/// `.git-std.toml`.
fn lint_stdin(input: &[u8], options: &[&str]) -> Assert {
    lint_stdin_in(tempfile::tempdir().unwrap().path(), input, options)
}

fn lint_stdin_in(dir: &std::path::Path, input: &[u8], options: &[&str]) -> Assert {
    Command::cargo_bin("git-std")
        .unwrap()
        .current_dir(dir)
        .args(["lint", "-"])
        .args(options)
        .write_stdin(input.to_vec())
        .assert()
}

#[test]
fn valid_message_exits_0() {
    lint_stdin(b"feat: ok\n", &[])
        .success()
        .stderr(contains("valid"));
}

#[test]
fn invalid_message_exits_1() {
    lint_stdin(b"bad\n", &[])
        .code(1)
        .stderr(contains("Got:      bad"));
}

#[test]
fn trailing_newlines_are_removed() {
    lint_stdin(b"feat: ok\r\n\n\n", &["--format", "json"])
        .success()
        .stdout(contains(r#""description":"ok""#));
    // The line end does not count for the length of the first line.
    let longest = format!("feat: {}\r", "x".repeat(94));
    lint_stdin(longest.as_bytes(), &["--strict"]).success();
}

#[test]
fn strict_mode_and_the_configuration_apply() {
    lint_stdin(b"zzz: ok", &[]).success();
    lint_stdin(b"zzz: ok", &["--strict"]).code(1);
    let dir = tempfile::tempdir().unwrap();
    let config = "types = [\"zzz\"]\nstrict = true\n";
    std::fs::write(dir.path().join(".git-std.toml"), config).unwrap();
    lint_stdin_in(dir.path(), b"zzz: ok", &[]).success();
    lint_stdin_in(dir.path(), b"feat: ok", &[]).code(1);
}

/// The command must not wait for input.
#[cfg(unix)]
#[test]
fn a_terminal_is_an_error() {
    use std::os::fd::FromRawFd;
    use std::process::Stdio;
    use std::time::{Duration, Instant};

    for (format, expected) in [
        ("text", "standard input is a terminal"),
        ("json", "GITSTD-INVALID-ARGUMENT"),
        // The document also lists all codes, so check the result.
        ("sarif", "\"ruleId\":\"GITSTD-INVALID-ARGUMENT\""),
    ] {
        let (mut master, mut slave) = (-1, -1);
        let null = std::ptr::null_mut;
        // SAFETY: openpty initializes two owned descriptors on success.
        let result = unsafe {
            libc::openpty(
                &mut master,
                &mut slave,
                null(),
                null().cast(),
                null().cast(),
            )
        };
        assert_eq!(result, 0, "openpty: {}", std::io::Error::last_os_error());
        // SAFETY: the successful openpty call returned these valid descriptors.
        let (_master, slave) = unsafe {
            (
                std::fs::File::from_raw_fd(master),
                std::fs::File::from_raw_fd(slave),
            )
        };
        let binary = Command::cargo_bin("git-std").unwrap();
        let mut child = std::process::Command::new(binary.get_program())
            .args(["lint", "-", "--format", format])
            .env("GIT_STD_NO_UPDATE_CHECK", "1")
            .stdin(Stdio::from(slave))
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(30);
        while child.try_wait().unwrap().is_none() {
            if Instant::now() > deadline {
                child.kill().unwrap();
                panic!("{format}: the command waits for input");
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let output = child.wait_with_output().unwrap();
        let text = [output.stdout, output.stderr].concat();
        let text = String::from_utf8_lossy(&text);
        assert_eq!(output.status.code(), Some(2), "{format}: {text}");
        assert!(text.contains(expected), "{format}: {text}");
    }
}

/// As for an inline message, a line that starts with `#` is part of the message.
#[test]
fn comment_lines_are_not_removed() {
    lint_stdin(b"# a comment\nfeat: ok\n", &[]).code(1);
}

#[test]
fn invalid_utf8_exits_2() {
    lint_stdin(b"feat: \xff\n", &[])
        .code(2)
        .stderr(contains("cannot read standard input"));
}

#[test]
fn invalid_utf8_is_a_read_error_in_json_and_sarif() {
    for (format, expected) in [
        ("json", "GITSTD-IO-READ"),
        ("sarif", "\"ruleId\":\"GITSTD-IO-READ\""),
    ] {
        lint_stdin(b"\xff", &["--format", format])
            .code(2)
            .stdout(contains(expected));
    }
}
