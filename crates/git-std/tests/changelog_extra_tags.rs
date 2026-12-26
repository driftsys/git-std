//! Tags that are not releases do not change the changelog.

use std::path::Path;

fn command(path: &Path, program: &std::ffi::OsStr, args: &[&str], hour: u32) -> String {
    let date = format!("2026-01-01T{hour:02}:00:00Z");
    let output = std::process::Command::new(program)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_COMMITTER_DATE", &date)
        .env("GIT_AUTHOR_DATE", &date)
        .current_dir(path)
        .output()
        .unwrap();
    assert!(output.status.success(), "{args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap()
}

fn git(path: &Path, args: &[&str], hour: u32) -> String {
    command(path, "git".as_ref(), args, hour)
}

/// All releases, and only the changes after the last one.
fn changelogs(path: &Path) -> [String; 2] {
    let program = assert_cmd::cargo::cargo_bin("git-std");
    [&["changelog", "--full"][..], &["changelog"]]
        .map(|args| command(path, program.as_ref(), args, 20))
}

/// Three releases, one hour after another, and a commit after them.
fn repository(is_annotated: bool) -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    let path = repo.path();
    git(path, &["init", "--quiet"], 0);
    git(path, &["config", "user.name", "Test"], 0);
    git(path, &["config", "core.excludesFile", "/dev/null"], 0);
    // The links show the previous release.
    git(
        path,
        &["remote", "add", "origin", "https://github.com/o/r.git"],
        0,
    );
    git(path, &["config", "user.email", "test@test.com"], 0);
    for (hour, version) in [(1, "v0.9.0"), (2, "v1.0.0"), (3, "v1.1.0"), (4, "")] {
        let subject = format!("feat: change for {hour}");
        git(
            path,
            &["commit", "--quiet", "--allow-empty", "-m", &subject],
            hour,
        );
        if is_annotated && !version.is_empty() {
            git(path, &["tag", "-a", "-m", version, version], hour);
        } else if !version.is_empty() {
            git(path, &["tag", version], hour);
        }
    }
    repo
}

#[test]
fn a_later_tag_on_the_commit_of_a_release() {
    for is_annotated in [true, false] {
        let repo = repository(is_annotated);
        let path = repo.path();
        let before = changelogs(path);
        for version in ["0.9.0", "1.0.0", "1.1.0", "Unreleased"] {
            assert!(before[0].contains(version), "{before:?}");
        }
        for (hour, name, release) in [
            (10, "stable", "v1.0.0"),
            (11, "v1.0.0-rc.1", "v1.0.0"),
            (12, "v0.9", "v0.9.0"),
        ] {
            let commit = format!("{release}^{{commit}}");
            git(path, &["tag", "-a", "-m", name, name, &commit], hour);
            assert_eq!(changelogs(path), before, "{name}");
        }
    }
}

#[test]
fn a_tag_of_a_tree_or_a_file() {
    let repo = repository(true);
    let path = repo.path();
    let before = changelogs(path);
    std::fs::write(path.join("file"), "text").unwrap();
    let blob = git(path, &["hash-object", "-w", "file"], 5);
    for (name, object) in [
        ("tree", "HEAD^{tree}"),
        ("v2.0.0", "HEAD^{tree}"),
        ("v3.0.0", blob.trim()),
    ] {
        git(path, &["tag", name, object], 10);
        git(
            path,
            &[
                "tag",
                "-a",
                "-m",
                name,
                &format!("{name}-annotated"),
                object,
            ],
            11,
        );
        assert_eq!(changelogs(path), before, "{name}");
    }
}

/// The tag with the configured prefix is the release, also if another one is newer.
#[test]
fn the_unreleased_changes_start_at_the_tag_with_the_prefix() {
    let repo = repository(true);
    let path = repo.path();
    std::fs::write(
        path.join(".git-std.toml"),
        "[versioning]\ntag_prefix = \"app-\"\n",
    )
    .unwrap();
    let commit = "v1.1.0^{commit}";
    git(path, &["tag", "-a", "-m", "app", "app-1.1.0", commit], 5);
    git(path, &["tag", "-a", "-m", "other", "v9.0.0", commit], 6);
    let [_, unreleased] = changelogs(path);
    assert!(unreleased.contains("compare/app-1.1.0..."), "{unreleased}");
}

/// The new tag names the release, but the release stays at its place in the history.
#[test]
fn a_later_tag_with_a_higher_rank_does_not_move_the_release() {
    for is_annotated in [true, false] {
        let repo = repository(is_annotated);
        let path = repo.path();
        let before = changelogs(path);
        for tag in ["v0.9.0", "v1.0.0", "v1.1.0"] {
            let commit = git(path, &["rev-parse", &format!("{tag}^{{commit}}")], 5);
            git(path, &["tag", "-d", tag], 5);
            git(path, &["tag", "-a", "-m", tag, &tag[1..], commit.trim()], 5);
        }
        // The links have the names of the new tags.
        let renamed = before.map(|text| {
            let parts = text.split("compare/v").collect::<Vec<_>>();
            parts.join("compare/").replace("...v", "...")
        });
        assert_eq!(changelogs(path), renamed);
        git(
            path,
            &["tag", "-a", "-m", "new", "v1.0.0", "1.0.0^{commit}"],
            10,
        );
        let renamed = renamed.map(|text| {
            text.replace("compare/1.0.0...", "compare/v1.0.0...")
                .replace("...1.0.0\n", "...v1.0.0\n")
        });
        assert_eq!(changelogs(path), renamed);
    }
}

/// The new tag has the same version, so the name of the section does not change.
#[test]
fn a_later_tag_with_the_same_version_does_not_change_the_name() {
    for (names, extra) in [
        (["v0.9.0", "v1.0.0", "v1.1.0"], "v1.0.0+build.5"),
        (["v2026.01.0", "v2026.02.0", "v2026.03.0"], "v2026.02"),
        (["core@0.9.0", "core@1.0.0", "core@1.1.0"], "stable"),
        (
            ["v2026.01.0.1", "v2026.02.0.1", "v2026.03.0.1"],
            "v2026.02.0",
        ),
    ] {
        for is_annotated in [true, false] {
            let repo = repository(false);
            let path = repo.path();
            for (old, new) in ["v0.9.0", "v1.0.0", "v1.1.0"].iter().zip(names) {
                let commit = git(path, &["rev-parse", old], 5);
                git(path, &["tag", "-d", old], 5);
                git(path, &["tag", "-a", "-m", new, new, commit.trim()], 5);
            }
            let before = changelogs(path);
            let commit = format!("{}^{{commit}}", names[1]);
            if is_annotated {
                git(path, &["tag", "-a", "-m", "new", extra, &commit], 10);
            } else {
                git(path, &["tag", extra, &commit], 10);
            }
            assert_eq!(changelogs(path), before, "{extra}");
        }
    }
}

/// A tag of a tree is not a release, but the name is used.
#[test]
fn a_bump_refuses_the_name_of_a_tag_of_a_tree() {
    let repo = repository(true);
    let path = repo.path();
    git(path, &["tag", "v1.2.0", "HEAD^{tree}"], 10);
    let before = git(path, &["rev-parse", "HEAD"], 10);
    let output = std::process::Command::new(assert_cmd::cargo::cargo_bin("git-std"))
        .args(["bump", "--release-as", "1.2.0"])
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .current_dir(path)
        .output()
        .unwrap();
    assert!(!output.status.success(), "{output:?}");
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(error.contains("already exists"), "{error}");
    assert_eq!(git(path, &["rev-parse", "HEAD"], 10), before);
    assert_eq!(git(path, &["status", "--porcelain"], 10), "");
}

#[test]
fn a_tag_of_a_tree_does_not_stop_the_changelog_of_a_package() {
    let repo = repository(true);
    let path = repo.path();
    let config = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"a\"\n";
    std::fs::write(path.join(".git-std.toml"), config).unwrap();
    std::fs::create_dir(path.join("a")).unwrap();
    std::fs::write(path.join("a/file"), "").unwrap();
    git(path, &["add", "."], 6);
    git(path, &["commit", "--quiet", "-m", "feat: package"], 6);
    git(path, &["tag", "a@9.0.0", "HEAD^{tree}"], 10);
    let program = assert_cmd::cargo::cargo_bin("git-std");
    let args = ["changelog", "--package", "a"];
    let printed = command(path, program.as_ref(), &args, 20);
    assert!(printed.contains("package"), "{printed}");
    assert!(!printed.contains("a@9.0.0"), "{printed}");
}

/// Before Git 2.44, `for-each-ref` follows only one tag.
#[test]
fn a_tag_of_a_release_tag_does_not_change_the_changelog() {
    let repo = repository(true);
    let path = repo.path();
    let before = changelogs(path);
    git(path, &["tag", "-a", "-m", "x", "stable", "v1.0.0"], 10);
    git(path, &["tag", "-a", "-m", "x", "tree", "HEAD^{tree}"], 10);
    git(path, &["tag", "-a", "-m", "x", "outer", "tree"], 10);
    assert_eq!(changelogs(path), before);
}

/// The release of another branch is newer than the last release of this one.
#[test]
fn a_release_on_another_branch_does_not_change_the_unreleased_part() {
    let repo = repository(true);
    let path = repo.path();
    let [_, before] = changelogs(path);
    let main = git(path, &["branch", "--show-current"], 5);
    git(
        path,
        &["checkout", "--quiet", "-b", "maintenance", "v1.0.0"],
        5,
    );
    let commit = ["commit", "--quiet", "--allow-empty", "-m", "fix: hotfix"];
    git(path, &commit, 12);
    git(path, &["tag", "-a", "-m", "x", "v1.0.1"], 12);
    git(path, &["checkout", "--quiet", main.trim()], 12);
    for is_merged in [false, true] {
        if is_merged {
            let merge = [
                "merge",
                "--quiet",
                "--no-ff",
                "-m",
                "chore: merge",
                "maintenance",
            ];
            git(path, &merge, 13);
        }
        let [full, unreleased] = changelogs(path);
        if !is_merged {
            assert_eq!(unreleased, before);
        }
        assert!(full.contains("[1.0.1]"), "{full}");
        let first = full.split("\n## ").nth(1).unwrap();
        for text in [first, &unreleased] {
            assert!(text.contains("change for 4"), "{text}");
            assert!(!text.contains("change for 3"), "{text}");
            assert!(!text.contains("hotfix"), "{text}");
        }
    }
}

#[test]
fn a_branch_without_a_release_has_no_compare_link() {
    let repo = repository(true);
    let path = repo.path();
    git(path, &["checkout", "--quiet", "--orphan", "new"], 5);
    let commit = ["commit", "--quiet", "--allow-empty", "-m", "feat: start"];
    git(path, &commit, 6);
    let [_, unreleased] = changelogs(path);
    assert!(unreleased.contains("start"), "{unreleased}");
    assert!(!unreleased.contains("change for"), "{unreleased}");
    assert!(!unreleased.contains("/compare/"), "{unreleased}");
}

/// A tag without a message has the date of its commit, so it can look older.
#[test]
fn a_tag_without_a_message_does_not_name_the_release() {
    for name in ["core@1.0.0", "release-1.0.0"] {
        let repo = repository(true);
        let path = repo.path();
        git(path, &["tag", "-a", "-m", "x", name, "v1.0.0^{commit}"], 10);
        git(path, &["tag", "-d", "v1.0.0"], 10);
        let before = changelogs(path);
        assert!(before[0].contains(name), "{before:?}");
        git(
            path,
            &["tag", "build-77", &format!("{name}^{{commit}}")],
            11,
        );
        assert_eq!(changelogs(path), before);
    }
}
