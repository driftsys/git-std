//! A release tag with the name of a directory does not stop `git std bump` if it is not the
//! last release of the package in this directory.

mod renamed_package_support;
mod version_file_support;

use renamed_package_support::*;
use version_file_support::{NO_USER_CONFIG, git, succeeds};

#[test]
fn a_tag_of_the_other_directory_with_the_same_name_does_not_stop_a_released_package() {
    let tags = ["web@1.4.2", "@s/web@1.4.2", "@s/site@1.0.0"];
    let repo = two_directories(("@s/web", "1.4.2"), "1.4.2", &tags);
    let path = repo.path();
    commit(path, "apps/web/new", "fix(site): change");
    assert_eq!(planned(path), ["@s/site 1.0.1 (1)"]);

    // Also if `web@1.4.2` is not the last release of `@s/web` any more.
    let web = manifest("@s/web", "1.4.3");
    commit_text(path, "packages/web/package.json", &web, "chore: release");
    git(path, &["tag", "@s/web@1.4.3"]);
    assert_eq!(planned(path), ["@s/site 1.0.1 (1)"]);
}

/// The versions of calver do not show which release is the last one.
#[test]
fn a_calver_package_with_a_release_under_its_name_continues_from_it() {
    let tags = ["@s/web@2020.1.0", "@s/api@2020.1.0"];
    let repo = workspace("monorepo = true\nscheme = \"calver\"\n", LIST, &tags);
    let path = repo.path();
    let web = manifest("@s/web", "2020.2.0");
    commit_text(path, "packages/web/package.json", &web, "chore: release");
    git(path, &["tag", "web@2020.2.0"]);
    commit(path, "packages/web/next", "fix(web): next");
    let planned = planned(path);
    assert_eq!(planned.len(), 1, "{planned:?}");
    assert!(planned[0].starts_with("@s/web 20"), "{planned:?}");
    assert!(planned[0].ends_with(" (3)"), "{planned:?}");
}

/// `packages/web` had the releases of `web`, and `apps/web` is another package.
#[test]
fn a_package_in_another_directory_with_the_same_name_is_released() {
    // `packages/web` has a new name and its new tag.
    let released = |site_tags: &[&str]| {
        let tags = [&["web@1.1.0"], site_tags].concat();
        let repo = two_directories(("web", "1.1.0"), "0.1.1", &tags);
        let web = manifest("web", "1.1.1");
        commit_text(
            repo.path(),
            "packages/web/package.json",
            &web,
            "fix(web): x",
        );
        git(repo.path(), &["tag", "web@1.1.1"]);
        repo
    };
    let repo = released(&["@s/site@0.1.1"]);
    let path = repo.path();
    let web = manifest("@s/web", "1.1.1");
    commit_text(
        path,
        "packages/web/package.json",
        &web,
        "chore(web): rename",
    );
    git(path, &["tag", "@s/web@1.1.1", "web@1.1.1"]);
    commit(path, "apps/web/new", "fix(site): change");
    assert_eq!(planned(path), ["@s/site 0.1.2 (1)"]);

    // `packages/web` is deleted, and `apps/web` is new.
    let files = [("packages/web/package.json", &*manifest("web", "1.1.1"))];
    let repo = npm(MONOREPO, TWO_LISTS, &files, &["web@1.1.1"]);
    let path = repo.path();
    git(path, &["rm", "-r", "--quiet", "packages/web"]);
    let site = manifest("@s/site", "0.1.0");
    commit_text(path, "apps/web/package.json", &site, "fix: add the site");
    assert_eq!(planned(path), ["@s/site 0.1.1 (1)"]);

    // `packages/web` has a new name and is now `libs/web`.
    for site_tags in [&["@s/site@0.1.1"][..], &[]] {
        let repo = released(site_tags);
        let path = repo.path();
        std::fs::create_dir(path.join("libs")).unwrap();
        git(path, &["mv", "packages/web", "libs/web"]);
        commit_text(path, "libs/web/package.json", &web, "refactor(web): move");
        commit(path, "libs/web/new", "fix(web): change");
        commit(path, "apps/web/new", "fix(site): change");
        if site_tags.is_empty() {
            assert_stops(path, "'@s/site' (tag 'web@1.1.1')", &[]);
        } else {
            assert_eq!(planned(path), ["@s/site 0.1.2 (1)", "@s/web 1.1.2 (2)"]);
        }
    }
}

/// The version files have 1.4.2. They do not confirm the release with the old name, or it is
/// not higher than the one with the new name.
#[test]
fn a_package_with_a_release_under_its_name_continues_from_it() {
    for (tags, later, expected) in [
        (&["web@1.1.0"][..], "@s/web@1.2.0", "@s/web 1.2.1 (1)"),
        (&["web@3.0.0"], "@s/web@1.0.0", "@s/web 1.0.1 (1)"),
        (&["@s/web@2.0.0"], "web@1.1.0", "@s/web 2.0.1 (2)"),
        (&["@s/web@1.1.0"], "web@1.1.0", "@s/web 1.1.1 (2)"),
        (&["@s/web@1.0.0"], "web@1.1.0", "@s/web 1.0.1 (2)"),
        (&["web@1.4.2"], "@s/web@1.4.2", "@s/web 1.4.3 (1)"),
        (&["web@1.4.2"], "@s/web@2.0.0", "@s/web 2.0.1 (1)"),
    ] {
        let tags = [tags, &["@s/api@2.0.0"]].concat();
        let repo = workspace(MONOREPO, LIST, &tags);
        git(repo.path(), &["tag", later]);
        commit(repo.path(), "packages/web/next", "fix(web): next");
        assert_eq!(planned(repo.path()), [expected], "{tags:?} {later}");
    }
}

#[test]
fn a_release_with_the_old_name_on_another_branch_does_not_stop_the_bump() {
    let tags = ["web@1.1.0", "@s/web@1.1.0", "@s/api@2.0.0"];
    let repo = workspace(MONOREPO, LIST, &tags);
    let path = repo.path();
    let major = manifest("@s/web", "2.0.0");
    commit_text(path, "packages/web/package.json", &major, "chore: release");
    git(path, &["tag", "@s/web@2.0.0"]);
    git(
        path,
        &["checkout", "--quiet", "-b", "maintenance", "v1.0.0"],
    );
    let patch = manifest("@s/web", "1.1.1");
    commit_text(path, "packages/web/package.json", &patch, "chore: release");
    git(path, &["tag", "web@1.1.1"]);
    git(path, &["checkout", "--quiet", "main"]);
    commit(path, "packages/web/next", "fix(web): next");
    assert_eq!(planned(path), ["@s/web 2.0.1 (1)"]);

    // The dates of the commits have no effect.
    for (directory_date, own_date) in [("2030-01-02", "2030-01-01"), ("2030-01-01", "2030-01-02")] {
        let repo = workspace(MONOREPO, LIST, &["@s/api@2.0.0"]);
        let path = repo.path();
        let commit_at = |date: &str| {
            let commit = ["commit", "--quiet", "--allow-empty", "-m", "fix: release"];
            let mut command = std::process::Command::new("git");
            let command = command.current_dir(path).args(commit).envs(NO_USER_CONFIG);
            let command = command.env("GIT_COMMITTER_DATE", format!("{date}T00:00:00Z"));
            assert!(command.status().unwrap().success());
        };
        git(
            path,
            &["checkout", "--quiet", "-b", "maintenance", "v1.0.0"],
        );
        commit_at(directory_date);
        git(path, &["tag", "web@1.1.0"]);
        git(path, &["checkout", "--quiet", "main"]);
        commit_at(own_date);
        git(path, &["tag", "@s/web@1.2.0"]);
        commit(path, "packages/web/next", "fix(web): next");
        assert_eq!(planned(path), ["@s/web 1.2.1 (1)"]);
    }
}

#[test]
fn a_tag_of_another_package_or_of_a_listed_package_does_not_stop_the_bump() {
    // `web` is the name of another package.
    let web = manifest("web", "1.4.2");
    let repo = workspace(MONOREPO, r#"["packages/*", "n"]"#, &["web@1.4.2"]);
    commit_text(repo.path(), "n/package.json", &web, "fix: add");
    succeeds(repo.path(), &["bump", "--dry-run"]);

    let listed = "[[packages]]\nname = \"@s/web\"\npath = \"packages/web\"\n";
    let repo = workspace(&format!("{MONOREPO}{listed}"), LIST, &["web@1.4.2"]);
    succeeds(repo.path(), &["bump", "--dry-run"]);

    // The package has the name of its directory.
    let files = [("packages/web/package.json", &*web)];
    let repo = npm(MONOREPO, LIST, &files, &["web@1.4.2"]);
    commit(repo.path(), "packages/web/new", "fix: change");
    assert_eq!(planned(repo.path()), ["web 1.4.3 (1)"]);

    // One version for all packages does not come from their tags.
    let repo = workspace(MONOREPO, LIST, &["web@1.4.2"]);
    succeeds(repo.path(), &["bump", "--stable", "--dry-run"]);

    // The first release of each package.
    let repo = workspace(MONOREPO, LIST, &[]);
    let expected = ["@s/api 2.1.0 (1)", "@s/web 1.5.0 (2)"];
    assert_eq!(planned(repo.path()), expected);
}

/// The configuration gives these tags to the root.
#[test]
fn a_tag_of_the_root_with_the_name_of_a_directory_does_not_stop_the_bump() {
    let config = format!("{MONOREPO}[versioning]\ntag_prefix = \"app@\"\n");
    for (version, expected) in [("0.3.0", "@s/app 0.3.1 (2)"), ("1.0.0", "@s/app 1.1.0 (2)")] {
        let app = manifest("@s/app", version);
        let files = [("packages/app/package.json", &*app)];
        let repo = npm(&config, LIST, &files, &["app@1.0.0"]);
        commit(repo.path(), "packages/app/new", "fix(app): change");
        assert_eq!(planned(repo.path()), [expected]);

        // Without this configuration, the tag can be a release of the package.
        std::fs::write(repo.path().join(".git-std.toml"), MONOREPO).unwrap();
        git(
            repo.path(),
            &["commit", "--quiet", "-am", "chore: configure"],
        );
        let command = ("@s/app@1.0.0", "app@1.0.0");
        let commands = [command];
        let commands = if version == "1.0.0" {
            &commands[..]
        } else {
            &[]
        };
        assert_stops(repo.path(), "'@s/app' (tag 'app@1.0.0')", commands);
    }
}
