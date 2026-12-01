#[path = "../support/mod.rs"]
mod support;

use std::process::Command;
use support::TestRepo;

fn repo_with_one_commit() -> TestRepo {
    let mut repo = TestRepo::new();
    repo.add_commit("chore: init");
    repo
}

fn commit_count(repo: &TestRepo) -> usize {
    repo.git(&["rev-list", "--count", "HEAD"]).parse().unwrap()
}

fn run_commit(repo: &TestRepo, args: &[&str]) -> std::process::Output {
    Command::new(TestRepo::bin_path())
        .current_dir(repo.path())
        .arg("commit")
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn commit_allow_empty_records_an_empty_commit() {
    let repo = repo_with_one_commit();
    let before = commit_count(&repo);

    let output = run_commit(
        &repo,
        &["--type", "fix", "-m", "record change", "--allow-empty"],
    );

    assert!(output.status.success(), "{output:?}");
    assert_eq!(commit_count(&repo), before + 1);
    assert_eq!(repo.git(&["diff-tree", "--no-commit-id", "-r", "HEAD"]), "");
    assert_eq!(
        repo.git(&["log", "-1", "--format=%s"]),
        "fix: record change"
    );
}

#[test]
fn commit_without_allow_empty_fails_on_a_clean_tree() {
    let repo = repo_with_one_commit();
    let before = commit_count(&repo);

    let output = run_commit(&repo, &["--type", "fix", "-m", "record change"]);

    assert!(!output.status.success(), "{output:?}");
    assert_eq!(commit_count(&repo), before);
}
