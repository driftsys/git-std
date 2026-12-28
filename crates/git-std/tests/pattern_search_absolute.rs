//! Absolute globs in custom version file entries.
mod release_support;
mod tag_support;
mod version_file_support;

use release_support::{commit_all, project, write};
use version_file_support::{succeeds, text};

#[test]
fn an_absolute_glob_inside_the_repository_updates_the_file() {
    let repo = project("", &[("docs/v.txt", "app 1.0.0\n")]);
    let root = repo.path().canonicalize().unwrap();
    let config = format!(
        "version_files=[{{path='{}/docs/*.txt', regex='app (.*)'}}]\n",
        root.display()
    );
    write(repo.path(), ".git-std.toml", config);
    commit_all(repo.path(), "chore: configure version file");

    let output = succeeds(repo.path(), &["bump", "--dry-run"]);
    let printed = text(&output.stderr);
    assert!(printed.contains("docs/v.txt"), "{printed}");
    assert!(!printed.contains("no files matched"), "{printed}");
}

#[cfg(unix)]
#[test]
fn an_absolute_glob_does_not_start_at_the_repository_root() {
    let config = "version_files=[{path='/docs/*.txt', regex='app (.*)'}]\n";
    let repo = project(config, &[("docs/v.txt", "app 1.0.0\n")]);

    let output = succeeds(repo.path(), &["bump", "--dry-run"]);
    let printed = text(&output.stderr);
    assert!(
        printed.contains("warning: no files matched version_files glob: /docs/*.txt"),
        "{printed}"
    );
    assert!(!printed.contains("docs/v.txt"), "{printed}");
}
