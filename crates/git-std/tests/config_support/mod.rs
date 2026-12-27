//! A repository with a `.git-std.toml` that cannot be used.
#![allow(dead_code)] // Each test file uses only a part.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

/// A way in which the configuration file can be broken.
#[derive(Clone, Copy, Debug)]
pub enum Broken {
    NotUtf8,
    Directory,
    #[cfg(unix)]
    LinkWithoutTarget,
    NotToml,
    /// A file without the permission to read it.
    #[cfg(unix)]
    NoPermission,
    /// A known key with a value of another type.
    WrongType,
    /// A known key of a table with a value of another type.
    NestedWrongType,
    /// A string that the key does not permit.
    ValueNotPermitted,
    /// A package without the required key `name`.
    PackageWithoutName,
    /// A version file without the required key `regex`.
    VersionFileWithoutRegex,
}

pub const STATES: &[Broken] = &[
    Broken::NotUtf8,
    Broken::Directory,
    #[cfg(unix)]
    Broken::LinkWithoutTarget,
    Broken::NotToml,
    #[cfg(unix)]
    Broken::NoPermission,
    Broken::WrongType,
    Broken::NestedWrongType,
    Broken::ValueNotPermitted,
    Broken::PackageWithoutName,
    Broken::VersionFileWithoutRegex,
];

pub fn isolated(program: impl AsRef<std::ffi::OsStr>, dir: &Path) -> Command {
    let mut command = Command::new(program);
    command
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_COUNT", "1")
        .env("GIT_CONFIG_KEY_0", "core.excludesFile")
        .env("GIT_CONFIG_VALUE_0", "/dev/null")
        .env("GIT_STD_NO_UPDATE_CHECK", "1")
        .env_remove("GIT_STD_SKIP_HOOKS");
    command
}

pub fn git(dir: &Path, args: &[&str]) -> String {
    let output = isolated("git", dir).args(args).output().unwrap();
    assert!(output.status.success(), "git {args:?}: {output:?}");
    String::from_utf8_lossy(&output.stdout).into_owned()
}

pub fn git_std(dir: &Path, args: &[&str]) -> Output {
    isolated(env!("CARGO_BIN_EXE_git-std"), dir)
        .args(["--color", "never"])
        .args(args)
        .output()
        .unwrap()
}

pub fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A repository with a release, one later feature and no configuration.
pub fn repository() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q"]);
    git(dir.path(), &["config", "user.name", "Test"]);
    git(dir.path(), &["config", "user.email", "test@example.com"]);
    git(dir.path(), &["config", "commit.gpgsign", "false"]);
    let manifest = "[package]\nname = \"a\"\nversion = \"1.0.0\"\n";
    fs::write(dir.path().join("Cargo.toml"), manifest).unwrap();
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-qm", "feat: first"]);
    git(dir.path(), &["tag", "-am", "v1.0.0", "v1.0.0"]);
    git(
        dir.path(),
        &["commit", "-qm", "feat: second", "--allow-empty"],
    );
    dir
}

/// Make the configuration of `dir` broken in `state`. Returns the cause that an
/// error message must give, or `None` if this user can still read the file, as
/// root can without the permission.
pub fn break_config(dir: &Path, state: Broken) -> Option<String> {
    let path = dir.join(".git-std.toml");
    match state {
        Broken::NotUtf8 => fs::write(&path, b"# caf\xe9\nstrict = true\n").unwrap(),
        Broken::Directory => fs::create_dir(&path).unwrap(),
        #[cfg(unix)]
        Broken::LinkWithoutTarget => {
            std::os::unix::fs::symlink("no-such-file", &path).unwrap();
            return Some("it is a link without a target".to_owned());
        }
        Broken::NotToml => {
            fs::write(&path, "[[broken\n").unwrap();
            return Some("TOML parse error".to_owned());
        }
        #[cfg(unix)]
        Broken::NoPermission => {
            use std::os::unix::fs::PermissionsExt;
            fs::write(&path, "strict = true\n").unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
        }
        Broken::WrongType => return invalid(&path, "strict = \"yes\"\n", "strict"),
        Broken::NestedWrongType => {
            return invalid(
                &path,
                "[versioning]\ntag_prefix = 5\n",
                "versioning.tag_prefix",
            );
        }
        Broken::ValueNotPermitted => return invalid(&path, "scheme = \"foo\"\n", "scheme"),
        Broken::PackageWithoutName => {
            return invalid(&path, "[[packages]]\npath = \"a\"\n", "packages[1].name");
        }
        Broken::VersionFileWithoutRegex => {
            let content = "[[version_files]]\npath = \"a.txt\"\n";
            return invalid(&path, content, "version_files[1].regex");
        }
    }
    // The words of the operating system.
    fs::read_to_string(&path).err().map(|e| e.to_string())
}

/// Write a configuration that is valid TOML with a problem at the key `cause`.
fn invalid(path: &Path, content: &str, cause: &str) -> Option<String> {
    fs::write(path, content).unwrap();
    Some(cause.to_owned())
}
