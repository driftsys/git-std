//! A bump that fails, or that has nothing to do, gives the same exit code and
//! the same kind of JSON document in monorepo mode as in single-package mode.

use std::path::Path;

use assert_cmd::Command;
use serde_json::Value;

const GIT_FAILURE: &str = "GITSTD-GIT-OPERATION";
const MODES: [&str; 2] = ["monorepo = false\n", MONOREPO];
const MONOREPO: &str = "monorepo = true\n\
    [[packages]]\nname = \"a\"\npath = \"crates/a\"\n\
    [[packages]]\nname = \"b\"\npath = \"crates/b\"\n";

/// Make Git ignore the configuration of the user and of the system.
const NO_USER_CONFIG: [(&str, &str); 2] = [
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
];

fn git(path: &Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .args(args)
        .envs(NO_USER_CONFIG)
        .current_dir(path)
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap()
}

/// Create a repository with the root at version 3.0.0, the package `a` at 1.0.0
/// and `b` at 2.0.0, the given `files`, and one new commit that changes `a`.
fn repository(config: &str, files: &[(&str, &str)], commit: &str) -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    let path = repo.path();
    let write = |name: &str, content: &str| {
        let file = path.join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, content).unwrap();
    };
    git(path, &["init", "--quiet", "--initial-branch=main"]);
    git(path, &["config", "user.name", "Test"]);
    git(path, &["config", "user.email", "test@test.com"]);
    write(".git-std.toml", config);
    write("VERSION", "3.0.0\n");
    write("crates/a/VERSION", "1.0.0\n");
    write("crates/b/VERSION", "2.0.0\n");
    for (name, content) in files {
        write(name, content);
    }
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", "chore: initialize"]);
    for tag in ["v3.0.0", "a@1.0.0", "b@2.0.0"] {
        git(path, &["tag", tag]);
    }
    write("crates/a/change", "new\n");
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", commit]);
    repo
}

fn workspace(config: &str, commit: &str) -> tempfile::TempDir {
    repository(config, &[], commit)
}

fn run(repo: &Path, args: &[&str]) -> std::process::Output {
    Command::cargo_bin("git-std")
        .unwrap()
        .arg("bump")
        .args(args)
        .envs(NO_USER_CONFIG)
        .env_remove("GIT_STD_SKIP_HOOKS")
        .current_dir(repo)
        .output()
        .unwrap()
}

/// Bump with JSON output and return the only document on stdout.
fn json(repo: &Path, args: &[&str], exit_code: i32) -> Value {
    let output = run(repo, &[args, &["--format", "json"]].concat());
    assert_eq!(output.status.code(), Some(exit_code), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap_or_else(|e| panic!("{e}: {output:?}"))
}

/// Bump and check the error, with JSON output or with text output.
fn assert_error(repo: &Path, args: &[&str], is_json: bool, code: &str, message: &str) {
    if !is_json {
        let output = run(repo, args);
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        assert_eq!(output.stdout, b"");
        let text = String::from_utf8(output.stderr).unwrap();
        // Lines before the error can contain the name of a tag or a file.
        let (_, error) = text.split_once("error: ").expect(&text);
        assert!(error.contains(message), "{message}: {text}");
        return;
    }
    let document = json(repo, args, 2);
    assert_eq!(document["status"], "error", "{document}");
    let diagnostics = document["diagnostics"].as_array().unwrap();
    assert_eq!(diagnostics.len(), 1, "{document}");
    assert_eq!(diagnostics[0]["code"], code, "{document}");
    let text = diagnostics[0]["message"].as_str().unwrap();
    assert!(text.contains(message), "{message}: {document}");
}

/// The branch, the names of the tags, and the changed files.
fn state(repo: &Path) -> (Option<String>, Vec<std::ffi::OsString>, String) {
    let branch = std::fs::read_to_string(repo.join(".git/refs/heads/main")).ok();
    let tags = std::fs::read_dir(repo.join(".git/refs/tags")).unwrap();
    let mut tags: Vec<_> = tags.map(|tag| tag.unwrap().file_name()).collect();
    tags.sort();
    (branch, tags, git(repo, &["status", "--porcelain"]))
}

/// The bump fails before any change, and so does a dry run.
fn assert_refused(repo: &Path, args: &[&str], code: &str, message: &str) {
    let before = state(repo);
    for is_json in [true, false] {
        for args in [args, &[args, &["--dry-run"]].concat()] {
            assert_error(repo, args, is_json, code, message);
            assert_eq!(state(repo), before);
        }
    }
}

/// The bump fails after it changed files. `check` runs after each failure.
#[cfg(unix)]
fn assert_failure(repo: &Path, args: &[&str], code: &str, message: &str, check: impl Fn()) {
    let start = git(repo, &["rev-parse", "HEAD"]);
    let tags = git(repo, &["tag"]);
    for is_json in [true, false] {
        assert_error(repo, args, is_json, code, message);
        check();

        git(repo, &["reset", "--quiet", "--hard", start.trim()]);
        git(repo, &["clean", "--quiet", "-d", "--force"]);
        for tag in git(repo, &["tag"]).lines() {
            if !tags.lines().any(|name| name == tag) {
                git(repo, &["tag", "--delete", tag]);
            }
        }
    }
}

/// Neither a release commit nor a new tag exists.
#[cfg(unix)]
fn assert_not_released(repo: &Path) {
    assert_eq!(head(repo), "feat: add");
    assert_eq!(git(repo, &["tag"]), "a@1.0.0\nb@2.0.0\nv3.0.0\n");
}

fn head(repo: &Path) -> String {
    git(repo, &["log", "-1", "--format=%s"]).trim().to_string()
}

#[cfg(unix)]
fn script(path: &Path, content: &str) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[cfg(unix)]
#[test]
fn a_failed_commit() {
    for config in MODES {
        let repo = workspace(config, "feat: add");
        script(
            &repo.path().join(".git/hooks/pre-commit"),
            "#!/bin/sh\nexit 1\n",
        );

        let check = || assert_not_released(repo.path());
        assert_failure(repo.path(), &[], GIT_FAILURE, "cannot create commit", check);
    }
}

#[cfg(unix)]
#[test]
fn a_failed_signature() {
    for config in MODES {
        let repo = workspace(config, "feat: add");
        git(repo.path(), &["config", "gpg.program", "false"]);

        let check = || assert_not_released(repo.path());
        assert_failure(
            repo.path(),
            &["--sign"],
            GIT_FAILURE,
            "failed to sign",
            check,
        );
    }
}

#[cfg(unix)]
#[test]
fn files_that_cannot_be_staged() {
    for config in MODES {
        let hook = (
            ".githooks/post-changelog.hooks",
            "! touch .git/index.lock\n",
        );
        let repo = repository(config, &[hook], "feat: add");

        assert_failure(repo.path(), &[], GIT_FAILURE, "cannot stage files", || {
            std::fs::remove_file(repo.path().join(".git/index.lock")).unwrap();
            assert_not_released(repo.path());
        });
    }
}

#[cfg(unix)]
#[test]
fn a_tag_that_cannot_be_created() {
    for (config, tag) in [
        (MODES[0], "v3.1.0"),
        (MODES[1], "v3.1.0"),
        (MODES[1], "a@1.1.0"),
    ] {
        for args in [&[][..], &["--sign"]] {
            let repo = workspace(config, "feat: add");
            script(
                &repo.path().join(".git/sign"),
                "#!/bin/sh\ncat >/dev/null\nprintf '\\n[GNUPG:] SIG_CREATED \\n' >&2\necho signature\n",
            );
            git(repo.path(), &["config", "gpg.program", ".git/sign"]);
            // Git cannot create a tag with the name of a directory of tags.
            git(repo.path(), &["tag", &format!("{tag}/other")]);

            let message = format!("cannot lock ref 'refs/tags/{tag}'");
            assert_failure(repo.path(), args, GIT_FAILURE, &message, || {
                let subject = head(repo.path());
                assert!(subject.starts_with("chore(release): "), "{subject}");
                // The root tag is the first one, and no tag follows a failed one.
                let created = git(repo.path(), &["tag", "--list", "*.1.0"]);
                let expected = if tag == "v3.1.0" { "" } else { "v3.1.0\n" };
                assert_eq!(created, expected);
            });
        }
    }
}

/// The target of the link is in a directory that does not exist. So the file is
/// missing for a reader, and cannot be created.
#[cfg(unix)]
#[test]
fn a_changelog_that_cannot_be_written() {
    for (config, directory) in [(MODES[0], ""), (MODES[1], ""), (MODES[1], "crates/a/")] {
        let repo = workspace(config, "feat: add");
        let changelog = repo.path().join(directory).join("CHANGELOG.md");
        std::os::unix::fs::symlink("missing/file", changelog).unwrap();
        git(repo.path(), &["add", "."]);
        git(repo.path(), &["commit", "--quiet", "--amend", "--no-edit"]);
        let message = format!("cannot write {directory}CHANGELOG.md");

        let check = || assert_not_released(repo.path());
        assert_failure(repo.path(), &[], "GITSTD-IO-WRITE", &message, check);
    }
}

#[test]
fn tags_that_cannot_be_read() {
    // A single-package bump gives only the message of Git, which depends on its
    // version: Git 2.56.1 can crash here.
    for (config, message) in [(MODES[0], ""), (MODES[1], "cannot read tags")] {
        let repo = workspace(config, "feat: add");
        let tag = repo.path().join(".git/refs/tags/broken");
        std::fs::write(tag, format!("{}\n", "1".repeat(40))).unwrap();

        assert_refused(repo.path(), &[], GIT_FAILURE, message);
    }
}

#[test]
fn a_bare_repository() {
    let source = workspace(MONOREPO, "feat: add");
    let repo = tempfile::tempdir().unwrap();
    let from = source.path().to_str().unwrap();
    git(repo.path(), &["clone", "--quiet", "--bare", from, "."]);
    for config in MODES {
        std::fs::write(repo.path().join(".git-std.toml"), config).unwrap();
        for is_json in [true, false] {
            let message = "bare repository not supported";
            assert_error(repo.path(), &["--dry-run"], is_json, GIT_FAILURE, message);
        }
    }
}

#[test]
fn commits_that_cannot_be_read() {
    let calver = MONOREPO.replacen("path =", "scheme = \"calver\"\npath =", 1);
    for config in [MONOREPO, &calver] {
        let repo = workspace(config, "feat: add");
        // Git needs the old tree to find the commits that change a directory.
        let tree = git(repo.path(), &["rev-parse", "HEAD~1^{tree}"]);
        let (directory, file) = tree.trim().split_at(2);
        std::fs::remove_file(repo.path().join(".git/objects").join(directory).join(file)).unwrap();

        assert_refused(repo.path(), &[], GIT_FAILURE, "a: cannot walk commits");
    }
}

#[test]
fn a_repository_without_commits() {
    for config in MODES {
        let repo = workspace(config, "feat: add");
        git(repo.path(), &["update-ref", "-d", "HEAD"]);

        // Without commits, each file counts as an uncommitted change.
        for is_json in [true, false] {
            let message = "cannot resolve HEAD";
            assert_error(repo.path(), &["--dry-run"], is_json, GIT_FAILURE, message);
        }
    }
}

/// Only the format of a repository with `scheme = "calver"` is checked before.
#[test]
fn a_calver_format_that_is_not_valid() {
    let format = "[versioning]\ncalver_format = \"NOPE\"\n";
    let error = "calver error: unknown calver format token: N";
    let own = MONOREPO.replacen("path =", "scheme = \"calver\"\npath =", 1);
    let repo = workspace(&format!("{own}{format}"), "feat: add");
    assert_refused(repo.path(), &[], "GITSTD-BUMP-PLAN", &format!("a: {error}"));

    // The version of `a` is already planned when the one of `b` fails.
    let second = format!("{MONOREPO}scheme = \"calver\"\n{format}");
    let repo = workspace(&second, "feat: add");
    std::fs::write(repo.path().join("crates/b/change"), "new\n").unwrap();
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "--quiet", "-m", "feat: change b"]);
    assert_refused(repo.path(), &[], "GITSTD-BUMP-PLAN", &format!("b: {error}"));

    // `b` gets a new version only because it depends on `a`.
    let dependent = format!(
        "monorepo = true\n{format}[[packages]]\nname = \"a\"\npath = \"crates/a\"\n\
        [[packages]]\nname = \"b\"\npath = \"crates/b\"\nscheme = \"calver\"\n"
    );
    let files = [
        ("Cargo.toml", "[workspace]\nmembers = [\"crates/*\"]\n"),
        (
            "crates/a/Cargo.toml",
            "[package]\nname = \"a\"\nversion = \"1.0.0\"\n",
        ),
        (
            "crates/b/Cargo.toml",
            "[package]\nname = \"b\"\nversion = \"2.0.0\"\n[dependencies]\na = { path = \"../a\" }\n",
        ),
    ];
    let repo = repository(&dependent, &files, "feat: add");
    assert_refused(repo.path(), &[], "GITSTD-BUMP-PLAN", &format!("b: {error}"));
}

#[test]
fn packages_that_do_not_exist() {
    let repo = workspace(MONOREPO, "feat: add");
    let filter = ["--package", "other"];
    assert_refused(
        repo.path(),
        &filter,
        "GITSTD-INVALID-ARGUMENT",
        "no packages matched",
    );

    let repo = workspace("monorepo = true\n", "feat: add");
    std::fs::remove_dir_all(repo.path().join("crates")).unwrap();
    git(
        repo.path(),
        &["commit", "--quiet", "--all", "-m", "chore: remove"],
    );
    assert_refused(repo.path(), &[], "GITSTD-BUMP-PLAN", "no packages found");
}

#[test]
fn nothing_to_bump() {
    for (config, args) in [
        (MODES[0], &[][..]),
        (MODES[0], &["--dry-run"]),
        (MODES[1], &[]),
        (MODES[1], &["--dry-run"]),
        (MODES[1], &["--package", "b"]),
    ] {
        let repo = workspace(config, "chore: add");

        let document = json(repo.path(), args, 0);

        assert_eq!(document["status"], "skipped", "{document}");
        assert_eq!(document["schema_version"], "1.0.0", "{document}");
        assert_eq!(document["tool_version"], env!("CARGO_PKG_VERSION"));
        let reason = document["reason"].as_str().unwrap();
        assert!(reason.contains("no bump-worthy commits found"), "{reason}");
        assert_eq!(head(repo.path()), "chore: add");
        let output = run(repo.path(), args);
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        assert_eq!(output.stdout, b"");
    }
}
