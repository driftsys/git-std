pub mod shallow_support;
use shallow_support::*;
use tempfile::TempDir;

fn monorepo(older_package: bool) -> TempDir {
    let repo = init();
    let dir = repo.path();
    std::fs::write(
        dir.join(".git-std.toml"),
        "monorepo = true\n[[packages]]\nname = \"core\"\npath = \"crates/core\"\n",
    )
    .unwrap();
    std::fs::write(dir.join("VERSION"), "1.0.0\n").unwrap();
    std::fs::create_dir_all(dir.join("crates/core")).unwrap();
    std::fs::write(
        dir.join("crates/core/Cargo.toml"),
        "[package]\nname = \"core\"\nversion = \"1.0.0\"\n",
    )
    .unwrap();
    commit(dir, "f", "chore: i1");
    commit(dir, "f", "chore: i2");
    if older_package {
        git(dir, &["tag", "-a", "core@1.0.0", "-m", "release"]);
        commit(dir, "crates/core/f", "feat!: core old");
    }
    commit(dir, "f", "chore: i3");
    commit(dir, "f", "chore: i4");
    git(dir, &["tag", "-a", "v1.0.0", "-m", "release"]);
    if older_package {
        commit(dir, "f", "fix: root");
    } else {
        git(dir, &["tag", "-a", "core@1.0.0", "-m", "release"]);
        commit(dir, "crates/core/f", "feat: core thing");
    }
    commit(dir, "f", "chore: last");
    repo
}

#[test]
fn a_package_without_its_tag_stops_the_bump() {
    let source = monorepo(true);
    let repo = clone(&source, &["--depth", "4"]);
    refused(&repo, &["--dry-run"], "of this branch");
}

#[test]
fn a_cut_package_range_names_its_tag() {
    let source = monorepo(true);
    let repo = clone(&source, &["--depth", "4"]);
    fetch_tag_alone(&repo, "core@1.0.0");
    refused(
        &repo,
        &["--dry-run", "--package", "core"],
        "since core@1.0.0",
    );
}

#[test]
fn complete_ranges_plan_as_the_full_repository() {
    let source = monorepo(false);
    let expected = plan(&source);
    let actual = plan(&clone(&source, &["--depth", "4"]));
    assert_eq!(expected["root_version"], "1.1.0");
    assert_eq!(expected["packages"][0]["new_version"], "1.1.0");
    assert_eq!(actual["root_version"], expected["root_version"]);
    assert_eq!(
        actual["packages"][0]["new_version"],
        expected["packages"][0]["new_version"]
    );
}

#[test]
fn a_cut_root_range_names_the_root_tag() {
    let source = monorepo(false);
    let repo = clone(&source, &["--depth", "1"]);
    fetch_tag_alone(&repo, "v1.0.0");
    fetch_tag_alone(&repo, "core@1.0.0");
    refused(&repo, &["--dry-run"], "since v1.0.0");
}

#[test]
fn a_side_branch_cut_at_the_first_package_change_stops_package_walks() {
    let source = monorepo(false);
    let dir = source.path();
    git(dir, &["switch", "-c", "short", "v1.0.0"]);
    commit(dir, "other", "fix: short");
    git(dir, &["merge", "--no-ff", "main", "-m", "chore: merge"]);
    let repo = clone(&source, &["--depth", "3"]);
    refused(&repo, &["--dry-run"], "since core@1.0.0");
    run(repo.path(), &["changelog", "--package", "core"])
        .code(1)
        .stdout("")
        .stderr(predicates::str::contains(
            "history since core@1.0.0 is not complete",
        ));
}
