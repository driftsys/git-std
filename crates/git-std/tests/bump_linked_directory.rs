//! Version files behind a symbolic link to a directory.
#![cfg(unix)]

use std::os::unix::fs::symlink;
use std::path::Path;

use assert_cmd::Command;

const ENTRY: &str = "[[version_files]]\npath = \"link/sub/app.txt\"\n\
    regex = 'version (\\S+)'\n";

fn git(path: &Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .current_dir(path)
        .output()
        .unwrap();
    assert!(output.status.success(), "{args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap()
}

/// Create a repository in `path` with `config`, the file `real/sub/app.txt`, the
/// release `v1.0.0` and one new feature.
fn repository(path: &Path, config: &str) {
    let write = |name: &str, content: &str| {
        let file = path.join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, content).unwrap();
    };
    std::fs::create_dir_all(path).unwrap();
    git(path, &["init", "--quiet"]);
    git(path, &["config", "user.name", "Test"]);
    git(path, &["config", "user.email", "test@test.com"]);
    git(path, &["config", "core.excludesFile", "/dev/null"]);
    write(".git-std.toml", config);
    write("VERSION", "1.0.0\n");
    write("real/sub/app.txt", "version 1.0.0\n");
    write("pkg/README.md", "pkg\n");
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", "chore: initialize"]);
    git(path, &["tag", "v1.0.0"]);
    git(path, &["tag", "pkg@1.0.0"]);
    write("pkg/change", "new\n");
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", "feat: add"]);
}

fn bump(repo: &Path, args: &[&str]) -> std::process::Output {
    Command::cargo_bin("git-std")
        .unwrap()
        .arg("bump")
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .current_dir(repo)
        .output()
        .unwrap()
}

/// `link` is a link to the directory `real`, and Git tracks it.
fn assert_refused(config: &str, shown: &str) {
    for args in [&[][..], &["--dry-run"], &["--no-commit"]] {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("repo");
        repository(&repo, config);
        symlink("real", repo.join("link")).unwrap();
        git(&repo, &["add", "link"]);
        git(&repo, &["commit", "--quiet", "-m", "chore: link"]);

        let output = bump(&repo, args);

        assert_eq!(output.status.code(), Some(2), "{args:?}: {output:?}");
        let printed = String::from_utf8(output.stderr).unwrap();
        let message = format!("cannot update {shown}: symbolic link");
        assert!(printed.contains(&message), "{args:?}: {printed}");
        assert_eq!(git(&repo, &["status", "--porcelain"]), "", "{args:?}");
    }
}

#[test]
fn a_file_behind_a_linked_directory_stops_the_bump() {
    assert_refused(ENTRY, "link/sub/app.txt");
}

#[test]
fn a_package_file_behind_a_linked_directory_stops_a_monorepo_bump() {
    let config = "monorepo = true\n[[packages]]\nname = \"pkg\"\npath = \"pkg\"\n\
        [[packages.version_files]]\npath = \"../link/sub/app.txt\"\nregex = 'version (\\S+)'\n";
    assert_refused(config, "pkg/../link/sub/app.txt");
}

/// Links above the repository are no problem, as for a temporary directory on macOS.
#[test]
fn a_repository_behind_a_link_gets_the_release() {
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().join("actual/repo");
    repository(&real, &ENTRY.replace("link/", "real/"));
    symlink("actual", dir.path().join("linked")).unwrap();
    let repo = dir.path().join("linked/repo");

    let output = bump(&repo, &[]);

    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let released = git(&repo, &["show", "HEAD:real/sub/app.txt"]);
    assert_eq!(released, "version 1.1.0\n");
}

/// The package itself is behind the link.
#[test]
fn a_package_behind_a_linked_directory_stops_a_monorepo_bump() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("repo");
    let config = "monorepo = true\n[[packages]]\nname = \"pkg\"\npath = \"link/pkg\"\n";
    repository(&repo, config);
    std::fs::create_dir_all(repo.join("real/pkg")).unwrap();
    std::fs::write(repo.join("real/pkg/VERSION"), "1.0.0\n").unwrap();
    symlink("real", repo.join("link")).unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "--quiet", "-m", "chore: link"]);

    let output = bump(&repo, &["--package", "pkg", "--release-as", "patch"]);

    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let printed = String::from_utf8(output.stderr).unwrap();
    let message = "cannot update link/pkg/VERSION: symbolic link";
    assert!(printed.contains(message), "{printed}");
    assert_eq!(git(&repo, &["status", "--porcelain"]), "");
}
