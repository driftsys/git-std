//! Version file and Cargo member searches in repositories with symbolic links.
#![cfg(unix)]

mod version_file_support;

use std::os::unix::fs::symlink;
use std::path::Path;
use version_file_support::{ends, released, repository, text};

const PACKAGES: [&str; 3] = ["core", "lint", "test"];
const IGNORE: (&str, &str) = (".gitignore", "node_modules\n");
const VERSION: (&str, &str) = ("VERSION", "1.0.0\n");

fn entry(pattern: &str) -> String {
    format!("[[version_files]]\npath = \"{pattern}\"\nregex = 'version (\\S+)'\n")
}

// Two cycles share core, so following links repeatedly branches the search.
fn link_packages(root: &Path) {
    for (package, dependency) in [
        ("core", "lint"),
        ("core", "test"),
        ("lint", "core"),
        ("test", "core"),
    ] {
        let modules = root.join(package).join("node_modules");
        std::fs::create_dir_all(&modules).unwrap();
        symlink(format!("../../{dependency}"), modules.join(dependency)).unwrap();
    }
}

#[test]
fn a_version_files_path_with_links_below_node_modules_ends() {
    let paths = PACKAGES.map(|package| format!("packages/{package}/version.txt"));
    let config = entry("packages/**/version.txt");
    let mut files = vec![VERSION, IGNORE, (".git-std.toml", &config)];
    files.extend(paths.iter().map(|path| (path.as_str(), "version 1.0.0\n")));
    let repo = repository(&files);
    link_packages(&repo.path().join("packages"));
    let output = ends(repo.path(), &["bump"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    for path in paths {
        assert_eq!(released(repo.path(), &path), "version 1.1.0\n", "{path}");
    }
}

fn manifest(package: &str) -> String {
    format!("[package]\nname = '{package}'\nversion = '1.0.0'\nedition = '2021'\n")
}

fn cargo_workspace(config: &str) -> tempfile::TempDir {
    let root = format!(
        "[workspace]\nmembers = ['crates/**/core', 'crates/**/lint', 'crates/**/test']\n{}",
        manifest("root")
    );
    let members = PACKAGES.map(|name| (format!("crates/{name}/Cargo.toml"), manifest(name)));
    let mut files = vec![IGNORE, (".git-std.toml", config), ("Cargo.toml", &root)];
    files.extend(
        members
            .iter()
            .map(|(path, content)| (path.as_str(), content.as_str())),
    );
    let repo = repository(&files);
    link_packages(&repo.path().join("crates"));
    repo
}

#[test]
fn the_members_of_a_cargo_workspace_with_links_below_node_modules_get_the_version() {
    let repo = cargo_workspace("");
    let output = ends(repo.path(), &["bump", "--dry-run"]);
    let report = text(&output.stderr);
    assert_eq!(output.status.code(), Some(0), "{report}");
    for package in PACKAGES {
        assert!(
            report.contains(&format!("crates/{package}/Cargo.toml 1.0.0 → 1.1.0")),
            "{report}"
        );
    }
    assert!(!report.contains("node_modules"), "{report}");
}

#[test]
fn the_packages_of_a_cargo_workspace_with_links_below_node_modules_are_found() {
    let repo = cargo_workspace("monorepo = true\n");
    for (message, code) in [("fix(lint): x", 0), ("fix(none): x", 1)] {
        let output = ends(repo.path(), &["lint", "--strict", message]);
        assert_eq!(output.status.code(), Some(code), "{output:?}");
    }
}

#[test]
fn a_file_below_node_modules_that_a_wildcard_reaches_is_not_written() {
    let source = "packages/core/version.txt";
    let repo = repository(&[
        VERSION,
        IGNORE,
        (".git-std.toml", &entry("packages/**/version.txt")),
        (source, "version 1.0.0\n"),
    ]);
    let installed = repo
        .path()
        .join("packages/core/node_modules/dep/version.txt");
    std::fs::create_dir_all(installed.parent().unwrap()).unwrap();
    std::fs::write(&installed, "version 1.0.0\n").unwrap();
    let output = ends(repo.path(), &["bump"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert_eq!(released(repo.path(), source), "version 1.1.0\n");
    assert_eq!(
        std::fs::read_to_string(installed).unwrap(),
        "version 1.0.0\n"
    );
}

#[test]
fn only_a_recursive_name_does_not_go_through_a_link() {
    for (pattern, link, target, refused) in [
        ("docs/**/v.txt", "docs/latest", "v2", None),
        (
            "docs/*/v.txt",
            "docs/latest",
            "v2",
            Some("docs/latest/v.txt"),
        ),
        (
            "docs/**/latest/v.txt",
            "docs/latest",
            "v2",
            Some("docs/latest/v.txt"),
        ),
        (
            "docs/**/*.txt",
            "docs/v2/link.txt",
            "v.txt",
            Some("docs/v2/link.txt"),
        ),
    ] {
        let repo = repository(&[
            VERSION,
            (".git-std.toml", &entry(pattern)),
            ("docs/v2/v.txt", "version 1.0.0\n"),
        ]);
        symlink(target, repo.path().join(link)).unwrap();
        let output = ends(repo.path(), &["bump", "--dry-run"]);
        let report = text(&output.stderr);
        if let Some(path) = refused {
            assert_eq!(output.status.code(), Some(2), "{pattern}: {report}");
            assert!(
                report.contains(&format!("cannot update {path}: symbolic link")),
                "{report}"
            );
        } else {
            assert_eq!(output.status.code(), Some(0), "{pattern}: {report}");
            assert!(report.contains("docs/v2/v.txt"), "{report}");
            assert!(!report.contains(link), "{report}");
        }
    }
}
