pub mod shallow_support;
use shallow_support::*;
use tempfile::TempDir;

fn packages(scheme: &str, root: bool) -> TempDir {
    let source = init();
    let dir = source.path();
    std::fs::write(
        dir.join(".git-std.toml"),
        format!(
            r#"monorepo = true
scheme = "{scheme}"
[[packages]]
name = "a"
path = "a"
[[packages]]
name = "b"
path = "b"
"#
        ),
    )
    .unwrap();
    for name in ["a", "b"] {
        std::fs::create_dir(dir.join(name)).unwrap();
        commit(dir, &format!("{name}/f"), "fix: initial");
    }
    commit(dir, "f", "fix: earlier");
    if root {
        git(dir, &["tag", "v1.0.0"]);
    }
    git(dir, &["tag", "a@1.0.0"]);
    commit(dir, "a/f", "fix: recent");
    source
}

#[test]
fn second_package_is_cut() {
    let repo = clone(&packages("semver", true), &["--depth", "2"]);
    refused(&repo, &["--dry-run"], "of this branch");
}

#[test]
fn selected_package_needs_root() {
    let repo = clone(&packages("semver", false), &["--depth", "2"]);
    refused(&repo, &["--dry-run", "--package", "a"], "of this branch");
}

#[test]
fn unselected_package_is_ignored() {
    let source = packages("semver", true);
    let repo = clone(&source, &["--depth", "2"]);
    compare(
        &clone(&source, &[]),
        &repo,
        &["bump", "--dry-run", "--package", "a", "--format", "json"],
    );
}

#[test]
fn patch_monorepo() {
    refused(
        &clone(&packages("patch", false), &["--depth", "1"]),
        &["--dry-run"],
        "of this branch",
    );
}

#[test]
fn calver_monorepo() {
    refused(
        &clone(&packages("calver", false), &["--depth", "1"]),
        &["--dry-run"],
        "of this branch",
    );
}

#[test]
fn history_precedes_release_as() {
    let repo = clone(&packages("semver", true), &["--depth", "2"]);
    refused(
        &repo,
        &["--dry-run", "--package", "b", "--release-as", "patch"],
        "of this branch",
    );
}
