pub mod shallow_support;
use shallow_support::*;

fn stops(dir: &std::path::Path) {
    run(dir, &["changelog"])
        .code(1)
        .stderr(predicates::str::contains(
            "history of this branch is not complete",
        ));
}

#[test]
fn linked_worktree() {
    let repo = clone(&origin("semver"), &["--depth", "1"]);
    let parent = tempfile::tempdir().unwrap();
    let path = parent.path().join("linked");
    git(
        repo.path(),
        &["worktree", "add", "--detach", path.to_str().unwrap()],
    );
    stops(&path);
}

#[test]
fn subdirectory() {
    let repo = clone(&origin("semver"), &["--depth", "1"]);
    let path = repo.path().join("sub");
    std::fs::create_dir(&path).unwrap();
    stops(&path);
}

#[cfg(unix)]
#[test]
fn unreadable_boundary() {
    use std::os::unix::fs::PermissionsExt;
    let repo = clone(&origin("semver"), &["--depth", "8"]);
    let path = repo.path().join(".git/shallow");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read(path).is_err() {
        run(repo.path(), &["changelog"])
            .failure()
            .stderr(predicates::str::contains("cannot read"));
    }
}
