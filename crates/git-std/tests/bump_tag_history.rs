//! A bump starts from the latest release in the history of the branch.

mod history_support;
mod tag_support;

use history_support::{MONOREPO, bump, commit, new_tags, run};
use tag_support::{git, ok, repo, tag};

/// The version 1.0.0 is released, and `stable-v1.0` is a branch for its fixes.
/// The main branch has the release 2.0.0.
fn with_stable_branch() -> tempfile::TempDir {
    let r = repo("", "1.0.0\n", "chore: initial");
    git(r.path(), &["tag", "v1.0.0"]);
    commit(r.path(), "new", "new\n", "feat: add");
    bump(r.path(), &["--stable"]);
    assert_eq!(new_tags(r.path()), "v2.0.0");
    git(r.path(), &["switch", "--quiet", "stable-v1.0"]);
    commit(r.path(), "fix", "fix\n", "fix: repair");
    r
}

#[test]
fn a_stable_branch_continues_its_own_versions() {
    let r = with_stable_branch();
    let version = run(r.path(), &["version"]);
    assert_eq!(String::from_utf8(version.stdout).unwrap().trim(), "1.0.0");

    bump(r.path(), &["--no-tag"]);

    assert_eq!(git(r.path(), &["show", "HEAD:VERSION"]), "1.0.1");
    ok(tag(r.path(), &["HEAD", "--branch", "stable-v1.0"]));
    assert_eq!(new_tags(r.path()), "v1.0.1");
    let changelog = git(r.path(), &["show", "HEAD:CHANGELOG.md"]);
    assert!(changelog.contains("repair"), "{changelog}");
    assert!(!changelog.contains("2.0.0"), "{changelog}");

    commit(r.path(), "fix", "again\n", "fix: repair again");
    bump(r.path(), &[]);
    assert_eq!(new_tags(r.path()), "v1.0.2");
    let changelog = git(r.path(), &["show", "HEAD:CHANGELOG.md"]);
    assert_eq!(changelog.matches("repair again").count(), 1, "{changelog}");

    git(r.path(), &["switch", "--quiet", "main"]);
    commit(r.path(), "next", "next\n", "fix: next");
    bump(r.path(), &[]);
    assert_eq!(new_tags(r.path()), "v2.0.1");
}

/// The branch also has the new feature that is after the release 1.0.0.
#[test]
fn each_level_starts_from_the_release_of_the_branch() {
    for (scheme, args, expected) in [
        ("semver", &[][..], "v1.1.0"),
        ("semver", &["--release-as", "patch"], "v1.0.1"),
        ("patch", &[], "v1.0.1"),
    ] {
        let r = with_stable_branch();
        let config = format!("scheme = \"{scheme}\"\n# test\n");
        commit(r.path(), ".git-std.toml", &config, "chore: configure");
        bump(r.path(), args);
        assert_eq!(new_tags(r.path()), expected, "{scheme} {args:?}");
    }
}

#[test]
fn a_monorepo_branch_continues_the_versions_of_the_root_and_a_package() {
    let r = repo(MONOREPO, "1.0.0\n", "chore: initial");
    commit(r.path(), "a/VERSION", "5.0.0\n", "chore: add a");
    git(r.path(), &["tag", "v1.0.0"]);
    git(r.path(), &["tag", "a@5.0.0"]);
    git(r.path(), &["branch", "stable"]);
    commit(r.path(), "a/new", "new\n", "feat!: change");
    bump(r.path(), &[]);
    assert_eq!(new_tags(r.path()), "a@6.0.0\nv2.0.0");
    git(r.path(), &["switch", "--quiet", "stable"]);
    commit(r.path(), "a/fix", "fix\n", "fix: repair");

    bump(r.path(), &[]);

    assert_eq!(new_tags(r.path()), "a@5.0.1\nv1.0.1");
    assert_eq!(git(r.path(), &["show", "HEAD:a/VERSION"]), "5.0.1");
    for file in ["HEAD:CHANGELOG.md", "HEAD:a/CHANGELOG.md"] {
        let changelog = git(r.path(), &["show", file]);
        assert!(changelog.contains("repair"), "{changelog}");
        assert!(!changelog.contains("initial"), "{changelog}");
    }
}

/// The release was tagged on another branch. A squash merge brought it to the
/// main branch, so its tag is not in the history.
fn after_squash_merge(config: &str, files: &[(&str, &str)], tags: &[&str]) -> tempfile::TempDir {
    let r = repo(config, "1.0.0\n", "chore: initial");
    commit(r.path(), "a/VERSION", "1.0.0\n", "chore: add a");
    git(r.path(), &["tag", "v1.0.0"]);
    git(r.path(), &["tag", "a@1.0.0"]);
    git(r.path(), &["switch", "--quiet", "--create", "release"]);
    for (file, content) in files {
        commit(r.path(), file, content, "chore(release): 1.1.0");
    }
    for name in tags {
        git(r.path(), &["tag", name]);
    }
    git(r.path(), &["switch", "--quiet", "main"]);
    git(r.path(), &["merge", "--quiet", "--squash", "release"]);
    git(r.path(), &["commit", "-m", "chore(release): 1.1.0 (#1)"]);
    commit(r.path(), "a/fix", "fix\n", "fix: repair");
    r
}

#[test]
fn a_tag_outside_the_history_counts_if_the_files_have_its_version() {
    let files = [("VERSION", "1.1.0\n"), ("a/VERSION", "1.1.0\n")];
    let r = after_squash_merge("", &files, &["v1.1.0"]);
    bump(r.path(), &[]);
    assert_eq!(new_tags(r.path()), "v1.1.1");

    let r = after_squash_merge(MONOREPO, &files, &["v1.1.0", "a@1.1.0"]);
    bump(r.path(), &[]);
    assert_eq!(new_tags(r.path()), "a@1.1.1\nv1.1.1");
}

/// A shallow clone has only a part of the history.
#[test]
fn a_shallow_clone_uses_the_tag_of_the_version_in_the_files() {
    let r = repo("", "1.0.0\n", "chore: initial");
    git(r.path(), &["tag", "v1.0.0"]);
    commit(r.path(), "new", "new\n", "fix: repair");
    let dir = tempfile::tempdir().unwrap();
    let url = format!("file://{}", r.path().display());
    git(
        dir.path(),
        &["clone", "--quiet", "--depth=1", &url, "clone"],
    );
    let clone = dir.path().join("clone");
    git(
        &clone,
        &["fetch", "--quiet", "--depth=1", "origin", "tag", "v1.0.0"],
    );
    git(&clone, &["config", "user.name", "Test"]);
    git(&clone, &["config", "user.email", "test@example.com"]);

    let version = run(&clone, &["version"]);
    assert_eq!(String::from_utf8(version.stdout).unwrap().trim(), "1.0.0");
    let output = run(&clone, &["bump"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("the history since v1.0.0 is not complete")
    );
    assert_eq!(new_tags(&clone), "");
    git(&clone, &["fetch", "--unshallow", "origin"]);
    bump(&clone, &[]);
    assert_eq!(new_tags(&clone), "v1.0.1");
}

/// Then nothing shows which release the branch contains.
#[test]
fn without_version_files_the_highest_tag_counts() {
    let r = repo("", "none\n", "chore: initial");
    git(r.path(), &["switch", "--quiet", "--create", "release"]);
    commit(r.path(), "new", "new\n", "chore(release): 1.0.0");
    git(r.path(), &["tag", "v1.0.0"]);
    git(r.path(), &["switch", "--quiet", "main"]);
    commit(r.path(), "fix", "fix\n", "fix: repair");
    bump(r.path(), &[]);
    assert_eq!(new_tags(r.path()), "v1.0.1");
}

/// The version in the files is better than a tag of another branch.
#[test]
fn a_branch_without_a_release_starts_from_the_version_in_the_files() {
    let r = repo("", "1.0.0\n", "chore: initial");
    git(r.path(), &["switch", "--quiet", "--create", "other"]);
    commit(r.path(), "VERSION", "2.0.0\n", "chore(release): 2.0.0");
    git(r.path(), &["tag", "v2.0.0"]);
    git(r.path(), &["switch", "--quiet", "main"]);
    commit(r.path(), "fix", "fix\n", "fix: repair");
    bump(r.path(), &[]);
    assert_eq!(new_tags(r.path()), "v1.0.1");
}

/// The newest date is the current version, also if its tag is on another branch.
#[test]
fn a_calver_package_uses_the_newest_tag_of_the_repository() {
    let config = MONOREPO.replace("path =", "scheme = \"calver\"\npath =");
    let r = repo(&config, "1.0.0\n", "chore: initial");
    commit(r.path(), "a/VERSION", "1.0.0\n", "feat: add");
    git(r.path(), &["tag", "v1.0.0"]);
    git(r.path(), &["branch", "other"]);
    commit(r.path(), "a/file", "newer\n", "feat: change");
    bump(r.path(), &[]);
    let first = git(r.path(), &["tag", "--list", "a@*"]);
    assert!(first.ends_with(".0"), "{first}");
    git(r.path(), &["switch", "--quiet", "other"]);
    commit(r.path(), "a/other", "new\n", "fix: repair");

    bump(r.path(), &["--package", "a"]);

    let tags = git(r.path(), &["tag", "--list", "a@*"]);
    let next = format!("{}.1", first.strip_suffix(".0").unwrap());
    assert!(tags.lines().any(|name| name == next), "{tags}");
}

/// The version of a package does not count for the root.
#[test]
fn a_package_with_a_higher_version_does_not_change_the_rule_for_the_root() {
    let crate_at = |name: &str, version: &str| {
        format!("[package]\nname = \"{name}\"\nversion = \"{version}\"\nedition = \"2021\"\n")
    };
    let workspace = "[workspace]\nresolver = \"2\"\nmembers = [\"a\"]\n";
    let root = format!("{workspace}\n{}", crate_at("r", "1.1.0"));
    let files = [
        ("VERSION", "1.1.0\n"),
        ("src/lib.rs", ""),
        ("a/src/lib.rs", ""),
        ("a/Cargo.toml", &*crate_at("a", "9.0.0")),
        ("Cargo.toml", &*root),
    ];
    let r = after_squash_merge(MONOREPO, &files, &["v1.1.0", "a@9.0.0"]);
    bump(r.path(), &[]);
    assert_eq!(new_tags(r.path()), "a@9.0.1\nv1.1.1");
}

/// The files have the next version already, so an earlier release counts.
#[test]
fn an_earlier_tag_outside_the_history_counts() {
    let release = [("VERSION", "1.1.0\n")];
    for version in ["1.1.1-dev", "1.2.0-SNAPSHOT", "1.1.0+local"] {
        let r = after_squash_merge("", &release, &["v1.1.0"]);
        commit(
            r.path(),
            "VERSION",
            &format!("{version}\n"),
            "chore: prepare",
        );
        let current = run(r.path(), &["version"]);
        assert_eq!(String::from_utf8(current.stdout).unwrap().trim(), "1.1.0");
        bump(r.path(), &[]);
        assert_eq!(new_tags(r.path()), "v1.1.1", "{version}");
    }
}

/// Without a version in the files, the history of the branch decides.
#[test]
fn a_branch_with_a_release_does_not_need_version_files() {
    let r = repo("", "none\n", "chore: initial");
    git(r.path(), &["tag", "v1.0.0"]);
    git(r.path(), &["switch", "--quiet", "--create", "other"]);
    commit(r.path(), "new", "new\n", "feat!: change");
    git(r.path(), &["tag", "v2.0.0"]);
    git(r.path(), &["switch", "--quiet", "main"]);
    commit(r.path(), "fix", "fix\n", "fix: repair");
    bump(r.path(), &[]);
    assert_eq!(new_tags(r.path()), "v1.0.1");
}

/// The context shows the same release as a bump. Calver uses the newest tag.
#[test]
fn the_context_shows_the_release_of_the_branch() {
    for (scheme, expected) in [
        ("semver", "no prerelease tag"),
        ("calver", "prerelease: rc.1"),
    ] {
        let r = repo(
            &format!("scheme = \"{scheme}\"\n"),
            "1.0.0\n",
            "chore: initial",
        );
        git(r.path(), &["tag", "v1.0.0"]);
        git(r.path(), &["switch", "--quiet", "--create", "other"]);
        commit(r.path(), "new", "new\n", "feat!: change");
        git(r.path(), &["tag", "v2.0.0-rc.1"]);
        git(r.path(), &["switch", "--quiet", "main"]);
        let output = run(r.path(), &["--context"]);
        let text = String::from_utf8(output.stdout).unwrap();
        assert!(text.contains(expected), "{scheme}: {text}");
    }
}

/// A placeholder in the files does not say which release the branch contains.
#[test]
fn the_version_zero_in_the_files_does_not_hide_the_tags() {
    for version in ["0.0.0", "0.0.0-development"] {
        let r = repo("", &format!("{version}\n"), "chore: initial");
        git(r.path(), &["switch", "--quiet", "--create", "release"]);
        commit(r.path(), "new", "new\n", "chore(release): 1.4.0");
        git(r.path(), &["tag", "v1.4.0"]);
        git(r.path(), &["switch", "--quiet", "main"]);
        commit(r.path(), "fix", "fix\n", "fix: repair");
        bump(r.path(), &[]);
        assert_eq!(new_tags(r.path()), "v1.4.1", "{version}");
    }
}

/// The packages `a` and `b`, where `b` depends on `a`, with their releases on
/// `main` and on the branch `stable`. A fix for `a` is on `stable`.
fn two_packages(template: &str) -> tempfile::TempDir {
    let config = format!("monorepo = true\n[versioning]\ntag_template = \"{template}\"\n");
    let r = repo(&config, "1.0.0\n", "chore: initial");
    let release = |a: &str, b: &str, root: &str| {
        let manifest = |name: &str, version: &str| {
            format!("[package]\nname = \"{name}\"\nversion = \"{version}\"\nedition = \"2021\"\n")
        };
        let dependency =
            format!("\n[dependencies]\na = {{ path = \"../a\", version = \"{a}\" }}\n");
        let write = |file: &str, content: &str| {
            let path = r.path().join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, content).unwrap();
        };
        write(
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"b\"]\n",
        );
        write("a/Cargo.toml", &manifest("a", a));
        write("b/Cargo.toml", &(manifest("b", b) + &dependency));
        write("a/src/lib.rs", "");
        write("b/src/lib.rs", "");
        write("VERSION", &format!("{root}\n"));
        git(r.path(), &["add", "."]);
        git(r.path(), &["commit", "-m", "chore(release): new versions"]);
        for (name, version) in [("a", a), ("b", b)] {
            let tag = template
                .replace("{name}", name)
                .replace("{version}", version);
            git(r.path(), &["tag", &tag]);
        }
        git(r.path(), &["tag", &format!("v{root}")]);
    };
    release("1.0.0", "3.0.0", "1.0.0");
    git(r.path(), &["branch", "stable"]);
    release("2.0.0", "4.0.0", "2.0.0");
    git(r.path(), &["switch", "--quiet", "stable"]);
    commit(r.path(), "a/fix", "fix\n", "fix: repair");
    r
}

#[test]
fn each_package_and_its_dependents_continue_their_versions() {
    let r = two_packages("{name}@{version}");
    bump(r.path(), &[]);
    assert_eq!(new_tags(r.path()), "a@1.0.1\nb@3.0.1\nv1.0.1");

    let r = two_packages("{name}/v{version}");
    bump(r.path(), &[]);
    assert_eq!(new_tags(r.path()), "a/v1.0.1\nb/v3.0.1\nv1.0.1");

    let r = two_packages("{name}@{version}");
    bump(r.path(), &["--package", "a", "--release-as", "minor"]);
    assert!(new_tags(r.path()).contains("a@1.1.0"));
}

/// The files of `b` are ahead, so only its tag gives the right version.
#[test]
fn the_tags_of_each_package_count_after_a_squash_merge() {
    let config = format!("{MONOREPO}[[packages]]\nname = \"b\"\npath = \"b\"\n");
    let files = [
        ("VERSION", "1.1.0\n"),
        ("a/VERSION", "1.1.0\n"),
        ("b/VERSION", "3.0.0\n"),
    ];
    let r = after_squash_merge(&config, &files, &["v1.1.0", "a@1.1.0", "b@3.0.0"]);
    commit(r.path(), "b/VERSION", "3.1.0-dev\n", "fix: prepare");
    bump(r.path(), &[]);
    assert_eq!(new_tags(r.path()), "a@1.1.1\nb@3.0.1\nv1.1.1");
}

#[test]
fn a_level_needs_a_release_of_the_package_on_this_branch() {
    let r = repo(MONOREPO, "1.0.0\n", "chore: initial");
    commit(r.path(), "a/VERSION", "1.0.0\n", "feat: add a");
    git(r.path(), &["switch", "--quiet", "--create", "other"]);
    commit(r.path(), "a/VERSION", "2.0.0\n", "chore(release): 2.0.0");
    git(r.path(), &["tag", "a@2.0.0"]);
    git(r.path(), &["switch", "--quiet", "main"]);
    let output = run(
        r.path(),
        &["bump", "--package", "a", "--release-as", "minor"],
    );
    assert_eq!(output.status.code(), Some(2));
    let text = String::from_utf8(output.stderr).unwrap();
    assert!(
        text.contains("'a' has no release tag on this branch"),
        "{text}"
    );
}

/// A branch can have the same name as a tag.
#[test]
fn a_branch_with_the_name_of_a_tag_does_not_hide_the_tag() {
    let r = with_stable_branch();
    git(r.path(), &["rm", "--quiet", "VERSION"]);
    git(r.path(), &["commit", "-m", "chore: remove the version"]);
    git(r.path(), &["branch", "v1.0.0"]);
    bump(r.path(), &["--release-as", "patch"]);
    assert_eq!(new_tags(r.path()), "v1.0.1");
}

/// The newest date is the current version, for a project and for the root.
#[test]
fn a_calver_project_uses_the_newest_tag_of_the_repository() {
    for monorepo in ["", MONOREPO] {
        let config = format!("scheme = \"calver\"\n{monorepo}");
        let r = repo(&config, "1.0.0\n", "chore: initial");
        commit(r.path(), "a/VERSION", "1.0.0\n", "chore: add a");
        git(r.path(), &["branch", "other"]);
        commit(r.path(), "new", "new\n", "feat: add");
        bump(r.path(), &[]);
        let first = git(r.path(), &["tag", "--list", "v*"]);
        git(r.path(), &["switch", "--quiet", "other"]);
        commit(r.path(), "fix", "fix\n", "fix: repair");
        let next = format!("{}.1", first.strip_suffix(".0").unwrap());
        // The tag of the package is also the newest one of the repository.
        bump(r.path(), &[]);
        assert!(
            new_tags(r.path()).lines().any(|name| name == next),
            "{next}"
        );
    }
}
