//! A bump refuses a version that is already released, for example on another
//! branch, before it changes anything.

mod history_support;
mod tag_support;

use std::path::Path;

use history_support::{MONOREPO, bump, commit, new_tags, run};
use tag_support::{git, ok, repo, tag};

/// `v1.0.1` is a release of another branch.
fn with_taken_version(config: &str) -> tempfile::TempDir {
    let r = repo(config, "1.0.0\n", "chore: initial");
    commit(r.path(), "a/VERSION", "1.0.0\n", "chore: add a");
    git(r.path(), &["tag", "v1.0.0"]);
    git(r.path(), &["tag", "a@1.0.0"]);
    git(r.path(), &["switch", "--quiet", "--create", "other"]);
    commit(r.path(), "a/VERSION", "1.0.1\n", "chore(release): 1.0.1");
    git(r.path(), &["tag", "v1.0.1"]);
    git(r.path(), &["switch", "--quiet", "main"]);
    commit(r.path(), "a/fix", "fix\n", "fix: repair");
    r
}

/// The bump fails and names `tag`. Nothing in the repository changes.
fn assert_taken(root: &Path, args: &[&str], tag: &str, exit_code: i32) {
    let state = || {
        let refs = git(root, &["for-each-ref"]);
        refs + &git(root, &["status", "--short", "--branch"])
    };
    let before = state();
    let output = run(root, &[&["bump"], args].concat());
    assert_eq!(output.status.code(), Some(exit_code), "{args:?} {output:?}");
    let text = [output.stdout, output.stderr].concat();
    let text = String::from_utf8(text).unwrap();
    assert!(
        text.contains(&format!("tag '{tag}' already exists")),
        "{text}"
    );
    assert_eq!(state(), before, "{args:?}");
}

#[test]
fn a_version_that_is_already_released_stops_the_bump() {
    let r = with_taken_version("");
    for args in [
        &[][..],
        &["--dry-run"],
        &["--dry-run", "--format", "json"],
        &["--no-tag"],
        &["--no-commit"],
        &["--release-as", "1.0.1"],
    ] {
        assert_taken(r.path(), args, "v1.0.1", 2);
    }
    bump(r.path(), &["--release-as", "1.0.2"]);
    assert_eq!(new_tags(r.path()), "v1.0.2");
    ok(tag(r.path(), &["HEAD"]));
}

/// The user can prepare a release again with an exact version.
#[test]
fn an_exact_version_without_a_tag_can_be_prepared_again() {
    let r = with_taken_version("");
    bump(r.path(), &["--release-as", "1.0.1", "--no-tag"]);
    assert_eq!(git(r.path(), &["show", "HEAD:VERSION"]), "1.0.1");
}

#[test]
fn a_released_version_stops_a_monorepo_bump() {
    let r = with_taken_version(MONOREPO);
    for args in [&[][..], &["--dry-run"], &["--no-tag"]] {
        assert_taken(r.path(), args, "v1.0.1", 2);
    }
    git(r.path(), &["tag", "a@1.0.1", "other"]);
    git(r.path(), &["tag", "--delete", "v1.0.1"]);
    assert_taken(r.path(), &[], "a@1.0.1", 2);

    commit(
        r.path(),
        "a/VERSION",
        "1.0.1\n",
        "chore: continue after 1.0.1",
    );
    bump(r.path(), &[]);
    assert_eq!(new_tags(r.path()), "a@1.0.2\nv1.0.1");
}

#[test]
fn a_released_version_stops_the_stable_branch() {
    let r = with_taken_version("");
    git(r.path(), &["tag", "v2.0.0", "other"]);
    for args in [&["--stable"][..], &["--stable", "--dry-run"]] {
        assert_taken(r.path(), args, "v2.0.0", 2);
    }
    bump(r.path(), &["--stable", "--minor"]);
    assert_eq!(new_tags(r.path()), "v1.1.0");
}

/// The advice in the message works with each scheme.
#[test]
fn a_bump_continues_after_a_version_that_the_files_contain() {
    for scheme in ["semver", "patch"] {
        let r = with_taken_version(&format!("scheme = \"{scheme}\"\n"));
        assert_taken(r.path(), &[], "v1.0.1", 2);
        commit(
            r.path(),
            "VERSION",
            "1.0.1\n",
            "chore: continue after 1.0.1",
        );
        bump(r.path(), &[]);
        assert_eq!(new_tags(r.path()), "v1.0.2", "{scheme}");
    }
}

/// A tag that is created after the preview changes the plan.
#[test]
fn a_new_tag_makes_the_expected_plan_invalid() {
    let r = with_taken_version("");
    git(r.path(), &["tag", "--delete", "v1.0.1"]);
    let preview = run(r.path(), &["bump", "--dry-run", "--format", "json"]);
    let preview: serde_json::Value = serde_json::from_slice(&preview.stdout).unwrap();
    git(r.path(), &["tag", "v1.0.1", "other"]);
    let plan = preview["plan_id"].as_str().unwrap();
    let args = ["bump", "--expect-plan", plan, "--format", "json"];
    let output = run(r.path(), &args);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("GITSTD-BUMP-PLAN-DIVERGED"), "{text}");
}
