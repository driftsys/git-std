//! `--version`, `-V` and `--update` count only before the command, and
//! `--update-check-bg` only as the only argument. A text or an option value of a
//! command with this content is not a global option (#810).

use std::ffi::OsStr;
use std::path::Path;
use std::process::{Command, Output};

const UPDATE: &str = "checking for updates";

/// A home directory and a `PATH` without the real `curl`, so that no test reaches
/// the network. `curl` fails there, and is the only program.
struct Sandbox {
    dir: tempfile::TempDir,
}

impl Sandbox {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let sandbox = Self { dir };
        for name in ["bin", "config", "work"] {
            std::fs::create_dir(sandbox.path().join(name)).unwrap();
        }
        let curl = sandbox.path().join("bin/curl");
        std::fs::write(&curl, "#!/bin/sh\nexit 22\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&curl, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        sandbox
    }

    fn path(&self) -> &Path {
        self.dir.path()
    }

    fn command<S: AsRef<OsStr>>(&self, args: &[S]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_git-std"));
        command
            .args(args)
            .current_dir(self.path().join("work"))
            .env("PATH", self.path().join("bin"))
            .env("HOME", self.path())
            .env("XDG_CONFIG_HOME", self.path().join("config"))
            .env("GIT_STD_NO_UPDATE_CHECK", "1")
            .env_remove("CLICOLOR_FORCE")
            .stdin(std::process::Stdio::null());
        command
    }

    /// The exit code, stdout and stderr.
    fn run<S: AsRef<OsStr>>(&self, args: &[S]) -> (i32, String, String) {
        output(&mut self.command(args))
    }
}

fn output(command: &mut Command) -> (i32, String, String) {
    let Output {
        status,
        stdout,
        stderr,
    } = command.output().unwrap();
    (
        status.code().unwrap(),
        String::from_utf8_lossy(&stdout).into_owned(),
        String::from_utf8_lossy(&stderr).into_owned(),
    )
}

#[test]
fn a_text_after_dashes_is_linted() {
    let sandbox = Sandbox::new();
    for message in ["--version", "-V", "--update", "--update-check-bg"] {
        let (code, stdout, stderr) = sandbox.run(&["lint", "--", message]);

        assert_eq!(code, 1, "{message}: {stdout}{stderr}");
        assert_eq!(stdout, "", "{message}");
        assert!(stderr.contains("invalid: "), "{message}: {stderr}");
        assert!(
            stderr.contains(&format!("Got:      {message}\n")),
            "{stderr}"
        );
    }
}

#[test]
fn a_commit_message_is_not_the_version_option() {
    let sandbox = Sandbox::new();
    let git = |args: &[&str]| {
        let output = Command::new("git")
            .args(args)
            .current_dir(sandbox.path().join("work"))
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_COUNT", "1")
            .env("GIT_CONFIG_KEY_0", "core.excludesFile")
            .env("GIT_CONFIG_VALUE_0", "/dev/null")
            .output()
            .unwrap();
        assert!(output.status.success(), "{args:?}: {output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    git(&["init", "-q"]);
    git(&["config", "user.name", "Test"]);
    git(&["config", "user.email", "test@example.com"]);
    git(&["commit", "-qm", "chore: start", "--allow-empty"]);
    std::fs::write(sandbox.path().join("work/file"), "x\n").unwrap();
    git(&["add", "file"]);

    let (code, stdout, stderr) = sandbox.run(&["commit", "--type", "fix", "-m", "-V"]);

    assert_eq!(code, 2, "{stdout}{stderr}");
    assert_eq!(stdout, "");
    assert!(stderr.starts_with("error: "), "{stderr}");
    assert_eq!(git(&["log", "--format=%s"]), "chore: start\n");
}

#[test]
fn a_global_option_after_a_command_is_a_usage_error() {
    let sandbox = Sandbox::new();
    for args in [
        ["bump", "--update"],
        ["bump", "--version"],
        ["init", "-V"],
        ["lint", "--update-check-bg"],
    ] {
        let (code, stdout, stderr) = sandbox.run(&args);

        assert_eq!(code, 2, "{args:?}: {stdout}{stderr}");
        assert_eq!(stdout, "", "{args:?}");
        let error = format!("error: unexpected argument '{}' found", args[1]);
        assert!(stderr.starts_with(&error), "{args:?}: {stderr}");
    }
}

/// This guards the forms without a command, which must stay. Windows finds its own
/// `curl.exe` before the one in `PATH`.
#[cfg(unix)]
#[test]
fn update_before_the_command_starts_the_update() {
    let sandbox = Sandbox::new();
    for args in [&["--update"][..], &["--color", "never", "--update"]] {
        let (code, stdout, stderr) = sandbox.run(args);

        assert_eq!(code, 1, "{args:?}: {stdout}{stderr}");
        assert!(stderr.contains(UPDATE), "{args:?}: {stderr}");
        assert!(
            stderr.contains("could not fetch latest release"),
            "{stderr}"
        );
    }
}

#[cfg(unix)]
#[test]
fn update_obeys_the_color_option() {
    let sandbox = Sandbox::new();
    let release = "#!/bin/sh\necho '{\"tag_name\":\"v0.0.1\"}'\n";
    std::fs::write(sandbox.path().join("bin/curl"), release).unwrap();
    for (when, has_color) in [("never", false), ("always", true)] {
        let (code, stdout, stderr) = sandbox.run(&["--color", when, "--update"]);

        assert_eq!(code, 0, "{when}: {stdout}{stderr}");
        assert!(stderr.contains("already up to date"), "{when}: {stderr}");
        assert_eq!(stderr.contains('\u{1b}'), has_color, "{when}: {stderr:?}");
    }
}

#[test]
fn version_next_to_update_starts_no_update() {
    let sandbox = Sandbox::new();
    for args in [["--update", "--version"], ["--version", "--update"]] {
        let (code, stdout, stderr) = sandbox.run(&args);

        assert_eq!(code, 0, "{args:?}: {stderr}");
        assert_eq!(stdout, format!("git-std {}\n", env!("CARGO_PKG_VERSION")));
        assert!(!stderr.contains(UPDATE), "{args:?}: {stderr}");
    }
    for args in [["--update", "--bogus"], ["--bogus", "--version"]] {
        let (code, stdout, stderr) = sandbox.run(&args);

        assert_eq!(code, 2, "{args:?}: {stderr}");
        assert_eq!(stdout, "", "{args:?}");
        assert!(stderr.contains("unexpected argument '--bogus'"), "{stderr}");
        assert!(!stderr.contains(UPDATE), "{args:?}: {stderr}");
    }
}

/// This guards the hint, which clap does not print.
#[test]
fn version_prints_the_version_and_the_update_hint() {
    let sandbox = Sandbox::new();
    let cache = sandbox.path().join("config/git-std");
    std::fs::create_dir(&cache).unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let content = format!("{{\"latest_version\":\"99.0.0\",\"checked_at\":{now}}}");
    std::fs::write(cache.join("update-check.json"), content).unwrap();

    for args in [&["--version"][..], &["-V"], &["--color", "never", "-V"]] {
        let mut command = sandbox.command(args);
        let (code, stdout, stderr) = output(command.env_remove("GIT_STD_NO_UPDATE_CHECK"));

        assert_eq!(code, 0, "{args:?}: {stdout}{stderr}");
        assert_eq!(stdout, format!("git-std {}\n", env!("CARGO_PKG_VERSION")));
        assert!(stderr.contains("a new release of git-std"), "{stderr}");
    }
}

/// The internal option must not become visible to the user.
#[test]
fn no_completion_script_contains_the_internal_option() {
    let sandbox = Sandbox::new();
    for shell in ["bash", "elvish", "fish", "powershell", "zsh"] {
        let (code, stdout, stderr) = sandbox.run(&["--completions", shell]);

        assert_eq!(code, 0, "{shell}: {stderr}");
        assert!(stdout.contains("completions"), "{shell}");
        assert!(!stdout.contains("update-check-bg"), "{shell}");
    }
}

#[cfg(unix)]
mod not_unicode {
    use super::*;
    use std::os::unix::ffi::OsStrExt;

    fn args<'a>(words: &[&'a str]) -> Vec<&'a OsStr> {
        let mut args: Vec<&OsStr> = words
            .iter()
            .map(|word| OsStr::from_bytes(word.as_bytes()))
            .collect();
        args.push(OsStr::from_bytes(b"\xff"));
        args
    }

    #[test]
    fn an_argument_is_a_usage_error() {
        let sandbox = Sandbox::new();
        for words in [
            &["lint"][..],
            &["lint", "--"],
            &["commit", "-m"],
            &["hook", "run", "pre-commit", "--"],
        ] {
            let (code, stdout, stderr) = sandbox.run(&args(words));

            assert_eq!(code, 2, "{words:?}: {stderr}");
            assert_eq!(stdout, "", "{words:?}");
            assert!(stderr.starts_with("error: invalid UTF-8"), "{stderr}");
        }
    }

    #[test]
    fn a_json_command_reports_it_as_json() {
        let sandbox = Sandbox::new();

        let (code, stdout, stderr) = sandbox.run(&args(&["lint", "--format", "json"]));

        assert_eq!(code, 2, "{stderr}");
        let document: serde_json::Value = serde_json::from_str(&stdout).unwrap();
        assert!(stdout.contains("GITSTD-INVALID-ARGUMENT"), "{document}");
    }

    #[test]
    fn a_path_is_accepted() {
        let sandbox = Sandbox::new();

        let (code, _, stderr) = sandbox.run(&args(&["lint", "--file"]));

        assert_eq!(code, 2, "{stderr}");
        assert!(stderr.contains("cannot read"), "{stderr}");
    }
}
