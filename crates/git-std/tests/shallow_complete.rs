pub mod shallow_support;
use shallow_support::*;
use tempfile::TempDir;

fn check(source: &TempDir, depth: &str, args: &[&str]) {
    let repo = complete_depth(source, depth);
    compare(&clone(source, &[]), &repo, args);
}

fn complete_depth(source: &TempDir, depth: &str) -> TempDir {
    let repo = clone(source, &["--depth", depth]);
    assert_eq!(
        git(repo.path(), &["rev-parse", "--is-shallow-repository"]),
        "true"
    );
    assert_eq!(
        git(repo.path(), &["rev-list", "--count", "HEAD", "--"]),
        git(source.path(), &["rev-list", "--count", "HEAD", "--"])
    );
    repo
}

fn cut_merge(tagged: bool, args: &[&str]) {
    let source = merged(tagged);
    let repo = complete_depth(&source, "4");
    // All commits are present, but Git hides the first side commit's parent.
    let output = run(repo.path(), args).code(1);
    if args == BUMP {
        let doc: serde_json::Value = serde_json::from_slice(&output.get_output().stdout).unwrap();
        assert_eq!(doc["diagnostics"][0]["code"], "GITSTD-HISTORY-INCOMPLETE");
    } else {
        output
            .stdout("")
            .stderr(predicates::str::contains("git fetch --unshallow --tags"));
    }
    compare(
        &clone(&source, &[]),
        &clone(&source, &["--depth", "5"]),
        args,
    );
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
        cut_merge(tagged, BUMP);
    }
}

#[test]
fn merged_next() {
    for tagged in [true, false] {
        cut_merge(tagged, NEXT);
    }
}

#[test]
fn merged_log() {
    for tagged in [true, false] {
        cut_merge(tagged, LOG);
    }
}

#[test]
fn merged_full() {
    for tagged in [false, true] {
        cut_merge(tagged, FULL);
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
