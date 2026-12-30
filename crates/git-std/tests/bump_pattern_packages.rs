//! Which entries of a monorepo the check of the patterns reads, and with which versions.

mod version_file_support;
use version_file_support::{git, repository, std_command, succeeds};

/// The root and the packages `a` and `b`, each with its lines of the configuration.
fn config(root: &str, a: &str, b: &str) -> String {
    let package = |name: &str, entry: &str| {
        let entry = entry.replace("[[version_files]]", "[[packages.version_files]]");
        format!("[[packages]]\nname = '{name}'\npath = '{name}'\n{entry}")
    };
    format!(
        "monorepo = true\n{root}{}{}",
        package("a", a),
        package("b", b)
    )
}

fn entry(path: &str, pattern: &str) -> String {
    format!("[[version_files]]\npath = '{path}'\nregex = '{pattern}'\n")
}

fn exit_code(repo: &tempfile::TempDir, args: &[&str]) -> Option<i32> {
    std_command(repo.path(), args).status.code()
}

#[test]
fn only_the_released_package_is_checked() {
    let config = config("", "", &entry("meta.txt", r"version: (\d+)"));
    let repo = repository(&[
        (".git-std.toml", &config),
        ("a/VERSION", "1.0.0"),
        ("b/VERSION", "1.0.0"),
        ("b/meta.txt", "version: 1.0.0"),
    ]);
    git(repo.path(), &["tag", "--force", "b@1.0.0"]);
    std::fs::write(repo.path().join("a/new"), "").unwrap();
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "-m", "feat: change a"]);
    let output = succeeds(repo.path(), &["bump", "--dry-run", "--format", "json"]);
    let plan = String::from_utf8_lossy(&output.stdout).to_string();
    assert!(
        plan.contains("a@1.1.0") && !plan.contains("b@1.1.0"),
        "{plan}"
    );
}

#[test]
fn each_package_is_checked_with_its_own_version() {
    for (pattern, code) in [
        (r"version: (\d+\.\d+)", 2),
        (r"version: (\d+\.\d+\.\d+)", 0),
    ] {
        let config = config("", "", &entry("meta.txt", pattern));
        let repo = repository(&[
            (".git-std.toml", &config),
            ("a/VERSION", "1.0.0"),
            ("b/VERSION", "2.0.0"),
            ("b/meta.txt", "version: 2.0.0-alpine"),
        ]);
        assert_eq!(
            exit_code(&repo, &["bump", "--dry-run"]),
            Some(code),
            "{pattern}"
        );
    }
}

#[test]
fn own_manifest_of_a_package_is_left_to_the_write() {
    let config = config("", &entry("Cargo.toml", r"version = .(\d+)"), "");
    let repo = repository(&[
        (".git-std.toml", &config),
        ("Cargo.toml", "[workspace]\nmembers = ['a']\n"),
        ("a/Cargo.toml", "[package]\nname = 'a'\nversion = '1.0.0'\n"),
        ("a/src/lib.rs", ""),
        ("b/VERSION", "1.0.0"),
    ]);
    succeeds(repo.path(), &["bump", "--dry-run"]);
}

/// `--stable` gives the package a new version too, so its built-in update writes the file.
#[test]
fn root_entry_for_the_manifest_of_a_package() {
    let config = config(&entry("a/Cargo.toml", r"version = .(\d+)"), "", "");
    let repo = repository(&[
        (".git-std.toml", &config),
        ("VERSION", "1.0.0"),
        ("Cargo.toml", "[workspace]\nmembers = ['a']\n"),
        ("a/Cargo.toml", "[package]\nname = 'a'\nversion = '1.0.0'\n"),
        ("a/src/lib.rs", ""),
        ("b/VERSION", "1.0.0"),
    ]);
    for (args, code) in [
        (&["bump", "--dry-run"][..], 2),
        (&["version", "--next"], 1),
        (&["version", "--label"], 1),
        (&["bump", "--stable", "--dry-run"], 0),
    ] {
        assert_eq!(exit_code(&repo, args), Some(code), "{args:?}");
    }
    // The preview does not reach the check directly before the release.
    succeeds(repo.path(), &["bump", "--stable"]);
}

/// Without a tag, the files give the current version of the root and of a package.
#[test]
fn untagged_calver_uses_the_version_from_the_files() {
    for is_root in [true, false] {
        for pattern in [r"version: (\d+)", "(version): (.*)"] {
            let entry = entry("meta.txt", pattern);
            let (root, a) = if is_root {
                (&*entry, "")
            } else {
                ("", &*entry)
            };
            let config = format!("scheme = 'calver'\n{}", config(root, a, ""));
            let repo = repository(&[
                (".git-std.toml", &config),
                ("VERSION", "1.0.0"),
                ("a/VERSION", "1.0.0"),
                ("b/VERSION", "1.0.0"),
                ("meta.txt", "version: 1.0.0"),
                ("a/meta.txt", "version: 1.0.0"),
            ]);
            git(repo.path(), &["tag", "-d", "v1.0.0", "a@1.0.0"]);
            assert_eq!(
                exit_code(&repo, &["bump", "--dry-run"]),
                Some(2),
                "{config}"
            );
            let code = if is_root { 1 } else { 0 };
            assert_eq!(
                exit_code(&repo, &["version", "--next"]),
                Some(code),
                "{config}"
            );
        }
    }
}

#[test]
fn only_the_selected_package_is_checked() {
    let config = config("", &entry("meta.txt", r"version: (\d+)"), "");
    let repo = repository(&[
        (".git-std.toml", &config),
        ("a/VERSION", "1.0.0"),
        ("a/meta.txt", "version: 1.0.0"),
        ("b/VERSION", "1.0.0"),
    ]);
    for (package, code) in [("a", 2), ("b", 0)] {
        let args = ["bump", "--dry-run", "--package", package];
        assert_eq!(exit_code(&repo, &args), Some(code), "{package}");
    }
}
