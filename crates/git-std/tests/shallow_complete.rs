pub mod shallow_support;
use shallow_support::*;
use tempfile::TempDir;

fn check(source: &TempDir, depth: &str, args: &[&str]) {
    let repo = clone(source, &["--depth", depth]);
    assert_eq!(
        git(repo.path(), &["rev-parse", "--is-shallow-repository"]),
        "true"
    );
    assert_eq!(
        git(repo.path(), &["rev-list", "--count", "HEAD", "--"]),
        git(source.path(), &["rev-list", "--count", "HEAD", "--"])
    );
    compare(&clone(source, &[]), &repo, args);
}

fn linear(count: usize, tagged: bool, file: &str) -> TempDir {
    let source = init();
    commit(source.path(), file, "feat: first");
    if tagged {
        git(source.path(), &["tag", "v1.0.0"]);
    }
    if count == 2 {
        commit(source.path(), file, "fix: second");
    }
    source
}

fn merged(tagged: bool) -> TempDir {
    let source = linear(2, tagged, "f");
    let dir = source.path();
    git(dir, &["switch", "-c", "side"]);
    for i in 1..=3 {
        commit(dir, "side", &format!("feat: change {i}"));
    }
    git(dir, &["switch", "main"]);
    commit(dir, "main", "fix: main");
    git(dir, &["merge", "--no-ff", "side", "-m", "Merge side"]);
    assert_eq!(git(dir, &["rev-list", "--count", "HEAD", "--"]), "7");
    source
}

const BUMP: &[&str] = &["bump", "--dry-run", "--format", "json"];
const NEXT: &[&str] = &["version", "--next"];
const LOG: &[&str] = &["changelog"];
const FULL: &[&str] = &["changelog", "--full"];

#[test]
fn one_commit() {
    check(&linear(1, false, "f"), "1", BUMP);
}

#[test]
fn two_commits() {
    check(&linear(2, false, "f"), "2", BUMP);
}

#[test]
fn root_boundary_next() {
    check(&linear(1, false, "f"), "1", NEXT);
}

#[test]
fn root_boundary_log() {
    check(&linear(2, false, "f"), "2", FULL);
    check(&linear(2, false, "f"), "2", LOG);
}

#[test]
fn root_boundary_full() {
    check(&linear(2, true, "f"), "2", FULL);
}

#[test]
fn package_without_tag() {
    let source = tagged_monorepo();
    git(source.path(), &["tag", "-d", "core@1.0.0"]);
    check(&source, "6", BUMP);
}

#[test]
fn merged_bump() {
    for tagged in [true, false] {
        check(&merged(tagged), "4", BUMP);
    }
}

#[test]
fn merged_next() {
    for tagged in [true, false] {
        check(&merged(tagged), "4", NEXT);
    }
}

#[test]
fn merged_log() {
    for tagged in [true, false] {
        check(&merged(tagged), "4", LOG);
    }
}

#[test]
fn merged_full() {
    for tagged in [false, true] {
        check(&merged(tagged), "4", FULL);
    }
}

#[test]
fn head_file_next() {
    check(&linear(2, true, "HEAD"), "2", NEXT);
}

#[test]
fn head_file_log() {
    check(&linear(2, true, "HEAD"), "2", LOG);
}

#[test]
fn head_file_full() {
    check(&linear(2, true, "HEAD"), "2", FULL);
}
