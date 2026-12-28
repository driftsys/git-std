pub mod shallow_support;
use shallow_support::*;
use tempfile::TempDir;

fn shape(name: &str) -> TempDir {
    let source = init();
    let dir = source.path();
    if name == "h4" {
        commit(dir, "r", "chore: root");
        commit(dir, "r", "chore: previous");
        git(dir, &["tag", "v0.9.0"]);
    }
    commit(dir, "a", "feat: base");
    git(dir, &["switch", "-c", "side"]);
    commit(dir, "s", "fix: side");
    if name == "h5" {
        git(dir, &["switch", "-c", "long", "main"]);
        for i in 1..=3 {
            commit(dir, "l", &format!("chore: long {i}"));
        }
    }
    git(dir, &["switch", "main"]);
    commit(dir, "t", "fix: release");
    git(dir, &["tag", "v1.0.0"]);
    commit(dir, "x", "chore: first");
    commit(dir, "x", "chore: second");
    let mut args = vec!["merge", "-m", "chore: merge", "side"];
    if name == "h5" {
        args.push("long");
    }
    git(dir, &args);
    clone(&source, &["--depth", "4"])
}

fn higher_tag() -> (TempDir, TempDir) {
    let source = init();
    let dir = source.path();
    commit(dir, "r", "chore: root");
    commit(dir, "r", "fix: old");
    git(dir, &["tag", "-a", "v1.0.0", "-m", "old"]);
    commit(dir, "r", "feat: shared");
    git(dir, &["switch", "-c", "side"]);
    commit(dir, "r", "fix: side");
    git(dir, &["tag", "-a", "v1.1.0", "-m", "side"]);
    git(dir, &["switch", "main"]);
    commit(dir, "r", "fix: main");
    commit(dir, "r", "chore: tip");
    let repo = clone(&source, &["--depth", "3", "--no-tags"]);
    fetch_tag_alone(&repo, "v1.0.0");
    git(
        repo.path(),
        &["fetch", "--depth", "2", "origin", "tag", "v1.1.0"],
    );
    (source, repo)
}

fn incomplete(repo: TempDir, args: &[&str]) {
    run(repo.path(), args)
        .code(1)
        .stdout("")
        .stderr(predicates::str::contains("is not complete"));
}

macro_rules! refusals {
    ($name:ident, $repo:expr, $bump:ident, $log:block) => {
        mod $name {
            use super::*;
            #[test]
            fn $bump() {
                incomplete($repo, &["bump", "--dry-run"]);
            }
            #[test]
            fn next() {
                incomplete($repo, &["version", "--next", "--label"]);
            }
            #[test]
            fn describe() {
                incomplete($repo, &["version", "--describe"]);
            }
            #[test]
            fn changelog() $log
            #[test]
            fn full() {
                incomplete($repo, &["changelog", "--full"]);
            }
            #[test]
            fn json() {
                let output = run($repo.path(), &["version", "--format", "json"])
                    .success()
                    .stderr("");
                let doc: serde_json::Value =
                    serde_json::from_slice(&output.get_output().stdout).unwrap();
                for key in ["next", "label", "describe"] {
                    assert_eq!(doc.get(key), Some(&serde_json::Value::Null));
                }
                assert_eq!(doc["diagnostics"][0]["code"], "GITSTD-HISTORY-INCOMPLETE");
                assert_eq!(doc["diagnostics"][0]["severity"], "warning");
            }
        }
    };
}

refusals!(h1, shape("h1"), bump_plan, {
    incomplete(shape("h1"), &["changelog"]);
});
refusals!(h4, shape("h4"), bump_plan, {
    incomplete(shape("h4"), &["changelog"]);
});
refusals!(h5, shape("h5"), bump_plan, {
    incomplete(shape("h5"), &["changelog"]);
});
refusals!(
    f,
    higher_tag().1,
    a_higher_tag_on_another_branch_stops_the_bump,
    {
        let (source, repo) = higher_tag();
        compare(&clone(&source, &[]), &repo, &["changelog"]);
    }
);

#[test]
fn h1_explicit_range() {
    incomplete(shape("h1"), &["changelog", "--range", "v1.0.0..HEAD"]);
}

#[test]
fn a_tag_fetched_alone_stops_the_bump_at_its_child() {
    let source = init();
    let dir = source.path();
    commit(dir, "r", "feat: first");
    for tag in ["v0.1.0", "v0.1.1", "v0.1.2"] {
        git(dir, &["tag", tag]);
    }
    commit(dir, "r", "fix: child");
    commit(dir, "r", "fix: tip");
    let repo = clone(&source, &["--depth", "2"]);
    git(
        repo.path(),
        &["fetch", "--depth", "1", "origin", "refs/tags/*:refs/tags/*"],
    );
    bump(&source, &["--dry-run"])
        .success()
        .stderr(predicates::str::contains("Analysing commits since v0.1.2"));
    incomplete(repo, &["bump", "--dry-run"]);
}
