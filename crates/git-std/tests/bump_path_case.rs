//! Entries in `version_files` whose path differs from the tracked one only in case, on a
//! file system that ignores case.

mod version_file_support;
use version_file_support::*;

use std::path::Path;

const CONTENT: &str = "app 1.0.0\n";
const RELEASED: &str = "app 1.1.0\n";
const PACKAGE_A: &str = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"a\"\n";

/// Whether the file system opens `created` also with the name `other`.
fn is_same_name(created: &str, other: &str) -> bool {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(created), "").unwrap();
    dir.path().join(other).exists()
}

fn ignores_case() -> bool {
    is_same_name("app.txt", "APP.TXT")
}

fn entry(table: &str, path: &str) -> String {
    format!("[[{table}]]\npath = \"{path}\"\nregex = 'app (.+)'\n")
}

/// A repository with one entry for `path`, in which Git tracks `tracked`.
fn with_entry(path: &str, tracked: &str) -> tempfile::TempDir {
    let config = entry("version_files", path);
    repository(&[(".git-std.toml", &config), (tracked, CONTENT)])
}

/// The bump stops with `message` and changes nothing.
fn assert_stops(repo: &Path, args: &[&str], tracked: &str, message: &str) {
    let state = || {
        [
            git(repo, &["status", "--porcelain"]),
            git(repo, &["for-each-ref"]),
            std::fs::read_to_string(repo.join(tracked)).unwrap(),
        ]
    };
    let before = state();
    let output = std_command(repo, &[&["bump"], args].concat());
    assert_eq!(output.status.code(), Some(2), "{args:?}: {output:?}");
    let printed = with_slashes(&(text(&output.stderr) + &text(&output.stdout)));
    assert!(printed.contains(message), "{args:?}: {printed}");
    assert_eq!(state(), before, "{args:?}");
}

#[test]
fn an_entry_with_another_case_stops_each_form_of_the_bump() {
    if !ignores_case() {
        return;
    }
    let repo = with_entry("App.txt", "app.txt");
    let message = "cannot update App.txt: Git tracks the file as app.txt";
    for args in [
        &[][..],
        &["--dry-run"],
        &["--no-commit"],
        &["--stable"],
        &["--stable", "--dry-run"],
        &["--format", "json"],
        &["--dry-run", "--format", "json"],
    ] {
        assert_stops(repo.path(), args, "app.txt", message);
    }
    let output = std_command(repo.path(), &["bump", "--format", "json"]);
    assert!(
        text(&output.stdout).contains("GITSTD-IO-WRITE"),
        "{output:?}"
    );
}

#[test]
fn another_case_in_a_directory_or_after_a_dot_stops_the_bump() {
    if !ignores_case() {
        return;
    }
    for (path, tracked, shown) in [
        ("Docs/app.txt", "docs/app.txt", "Docs/app.txt"),
        ("Docs/*.txt", "docs/app.txt", "Docs/app.txt"),
        ("./App.txt", "app.txt", "App.txt"),
        ("CAF\u{c9}.txt", "caf\u{e9}.txt", "CAF\u{c9}.txt"),
    ] {
        let repo = with_entry(path, tracked);
        let message = format!("cannot update {shown}: Git tracks the file as {tracked}");
        assert_stops(repo.path(), &[], tracked, &message);
    }
}

/// Git keeps the old name after a rename that changes only the case.
#[test]
fn the_tracked_name_counts_and_not_the_one_on_the_disk() {
    if !ignores_case() {
        return;
    }
    let renamed = |path: &str| {
        let repo = with_entry(path, "app.txt");
        std::fs::rename(repo.path().join("app.txt"), repo.path().join("App.txt")).unwrap();
        assert_eq!(git(repo.path(), &["status", "--porcelain"]), "");
        repo
    };
    let message = "cannot update App.txt: Git tracks the file as app.txt";
    for path in ["App.txt", "A*.txt"] {
        assert_stops(renamed(path).path(), &[], "app.txt", message);
    }
    let repo = renamed("app.txt");
    succeeds(repo.path(), &["bump"]);
    assert_eq!(released(repo.path(), "app.txt"), RELEASED);
}

#[test]
fn an_entry_of_a_package_with_another_case_stops_the_bump() {
    if !ignores_case() {
        return;
    }
    for (path, tracked, shown) in [
        ("App.txt", "a/app.txt", "a/App.txt"),
        ("../Root.txt", "root.txt", "a/../Root.txt"),
    ] {
        let config = PACKAGE_A.to_string() + &entry("packages.version_files", path);
        let repo = repository(&[(".git-std.toml", &config), (tracked, CONTENT)]);
        let message = format!("cannot update {shown}: Git tracks the file as {tracked}");
        for args in [&[][..], &["--dry-run"], &["--dry-run", "--format", "json"]] {
            assert_stops(repo.path(), args, tracked, &message);
        }
    }
}

#[test]
fn an_entry_of_the_root_of_a_monorepo_with_another_case_stops_the_bump() {
    if !ignores_case() {
        return;
    }
    let config = entry("version_files", "App.txt");
    let config = format!("monorepo = true\n{config}[[packages]]\nname = \"a\"\npath = \"a\"\n");
    let repo = repository(&[(".git-std.toml", &config), ("app.txt", CONTENT)]);
    let message = "cannot update App.txt: Git tracks the file as app.txt";
    for args in [&[][..], &["--dry-run"]] {
        assert_stops(repo.path(), args, "app.txt", message);
    }
}

/// The rule does not depend on the change that the bump would make.
#[test]
fn a_file_with_the_new_version_or_another_update_stops_the_bump() {
    if !ignores_case() {
        return;
    }
    let repo = with_entry("App.txt", "app.txt");
    std::fs::write(repo.path().join("app.txt"), RELEASED).unwrap();
    git(repo.path(), &["commit", "--quiet", "-am", "feat: prepare"]);
    let message = "cannot update App.txt: Git tracks the file as app.txt";
    assert_stops(repo.path(), &[], "app.txt", message);

    let config = "[[version_files]]\npath = \"version\"\nregex = '(.+)'\n";
    let repo = repository(&[(".git-std.toml", config), ("VERSION", "1.0.0\n")]);
    let message = "cannot update version: Git tracks the file as VERSION";
    assert_stops(repo.path(), &[], "VERSION", message);
}

/// The bump does not write such a file, so the release is complete.
#[test]
fn a_file_without_a_version_does_not_stop_the_bump() {
    if !ignores_case() {
        return;
    }
    let config = entry("version_files", "**/*.md");
    let files = [
        (".git-std.toml", config.as_str()),
        ("docs/readme.md", "text\n"),
        ("other/app.md", CONTENT),
    ];
    let repo = repository(&files);
    std::fs::rename(repo.path().join("docs"), repo.path().join("Docs")).unwrap();
    succeeds(repo.path(), &["bump"]);
    assert_eq!(released(repo.path(), "other/app.md"), RELEASED);

    let config = entry("version_files", "App.txt");
    let repo = repository(&[(".git-std.toml", &config), ("app.txt", "text\n")]);
    let output = succeeds(repo.path(), &["bump"]);
    let printed = text(&output.stderr);
    assert!(
        printed.contains("App.txt: pattern did not match"),
        "{printed}"
    );
    assert_eq!(released(repo.path(), "app.txt"), "text\n");
}

/// Only the bump of the package `m` writes the file.
#[test]
fn an_entry_of_a_package_that_is_not_written_does_not_stop_the_bump() {
    if !ignores_case() {
        return;
    }
    let config = PACKAGE_A.to_string()
        + "[[packages]]\nname = \"m\"\npath = \"m\"\n"
        + &entry("packages.version_files", "App.txt");
    for args in [&["bump", "--package", "a"][..], &["bump", "--stable"]] {
        let files = [
            (".git-std.toml", config.as_str()),
            ("a/VERSION", "1.0.0\n"),
            ("m/app.txt", CONTENT),
        ];
        let repo = repository(&files);
        succeeds(repo.path(), args);
        assert_eq!(released(repo.path(), "m/app.txt"), CONTENT, "{args:?}");
        let message = "cannot update m/App.txt: Git tracks the file as m/app.txt";
        assert_stops(
            repo.path(),
            &["--package", "m", "--release-as", "patch"],
            "m/app.txt",
            message,
        );
    }
}

/// Git can track two names that open one file.
#[test]
fn a_second_tracked_name_does_not_stop_the_bump() {
    if !ignores_case() {
        return;
    }
    let repo = with_entry("app.txt", "app.txt");
    let object = git(repo.path(), &["rev-parse", "HEAD:app.txt"]);
    let second = format!("100644,{},App.txt", object.trim());
    git(
        repo.path(),
        &["update-index", "--add", "--cacheinfo", &second],
    );
    assert_eq!(
        git(repo.path(), &["ls-files", "*.txt"]),
        "App.txt\napp.txt\n"
    );
    succeeds(repo.path(), &["bump", "--dry-run"]);
}

/// Here the names belong to two files, and the bump writes the one of the entry.
#[test]
fn a_file_system_that_keeps_the_names_apart_does_not_stop_the_bump() {
    if ignores_case() {
        return;
    }
    let files = |config: &str| {
        let repo = repository(&[(".git-std.toml", config), (".gitignore", "/App.txt\n")]);
        std::fs::write(repo.path().join("App.txt"), CONTENT).unwrap();
        repo
    };
    let repo = files(&entry("version_files", "App.txt"));
    std::fs::write(repo.path().join("app.txt"), CONTENT).unwrap();
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "--quiet", "-m", "chore: add"]);
    succeeds(repo.path(), &["bump", "--no-commit"]);
    let content = |name: &str| std::fs::read_to_string(repo.path().join(name)).unwrap();
    assert_eq!(
        [content("App.txt"), content("app.txt")],
        [RELEASED, CONTENT]
    );

    #[cfg(unix)]
    {
        let repo = files(&entry("version_files", "App.txt"));
        std::os::unix::fs::symlink("App.txt", repo.path().join("app.txt")).unwrap();
        git(repo.path(), &["add", "."]);
        git(repo.path(), &["commit", "--quiet", "-m", "chore: link"]);
        succeeds(repo.path(), &["bump", "--no-commit"]);
    }
}

/// The path of the package has another case, and not the one of the entry. The release
/// commit does not contain the file (#808).
#[test]
fn the_path_of_a_package_does_not_stop_the_bump() {
    if !ignores_case() {
        return;
    }
    let config = PACKAGE_A.replace("path = \"a\"", "path = \"A\"")
        + &entry("packages.version_files", "app.txt");
    let repo = repository(&[(".git-std.toml", &config), ("a/app.txt", CONTENT)]);
    let args = ["bump", "--package", "a", "--release-as", "patch"];
    succeeds(repo.path(), &args);
    let tags = git(repo.path(), &["tag", "--points-at", "HEAD"]);
    assert!(tags.lines().any(|tag| tag == "a@1.0.1"), "{tags}");
}

/// Some file systems open a name in both Unicode forms.
#[test]
fn an_accented_letter_in_another_unicode_form_does_not_stop_the_bump() {
    let (composed, decomposed) = ("caf\u{e9}.txt", "cafe\u{301}.txt");
    if !is_same_name(composed, decomposed) {
        return;
    }
    for (path, created) in [
        (composed, decomposed),
        (decomposed, composed),
        (composed, composed),
    ] {
        let repo = with_entry(path, created);
        succeeds(repo.path(), &["bump"]);
        assert_eq!(released(repo.path(), composed), RELEASED, "{path:?}");
    }
}

/// Such a file is not in the release, with any name.
#[test]
fn an_ignored_file_does_not_stop_the_bump() {
    if !ignores_case() {
        return;
    }
    let config = entry("version_files", "App.txt");
    let repo = repository(&[
        (".git-std.toml", &config),
        (".gitignore", "app.txt\n"),
        ("app.txt", CONTENT),
    ]);
    succeeds(repo.path(), &["bump"]);
}

#[test]
fn a_linked_worktree_and_a_subdirectory_are_checked() {
    if !ignores_case() {
        return;
    }
    let repo = with_entry("App.txt", "app.txt");
    let other = tempfile::tempdir().unwrap();
    let worktree = other.path().join("worktree");
    let name = worktree.to_str().unwrap();
    git(repo.path(), &["worktree", "add", "-b", "other", name]);
    let message = "cannot update App.txt: Git tracks the file as app.txt";
    assert_stops(&worktree, &["--yes"], "app.txt", message);
    let output = std_command(&repo.path().join("a"), &["bump"]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(text(&output.stderr).contains(message), "{output:?}");
}

/// Only a dry run accepts a file that is not committed.
#[test]
fn a_file_that_is_only_in_the_index_is_checked() {
    if !ignores_case() {
        return;
    }
    let config = entry("version_files", "App.txt");
    let repo = repository(&[(".git-std.toml", &config)]);
    std::fs::write(repo.path().join("app.txt"), CONTENT).unwrap();
    git(repo.path(), &["add", "app.txt"]);
    let message = "cannot update App.txt: Git tracks the file as app.txt";
    assert_stops(repo.path(), &["--dry-run"], "app.txt", message);
}

/// The user enters the repository with another case.
#[test]
fn a_root_with_another_case_does_not_stop_the_bump() {
    if !ignores_case() {
        return;
    }
    let repo = with_entry("docs/app.txt", "docs/app.txt");
    let name = repo.path().file_name().unwrap().to_str().unwrap();
    let swapped: String = name
        .chars()
        .map(|c| match c.is_ascii_lowercase() {
            true => c.to_ascii_uppercase(),
            false => c.to_ascii_lowercase(),
        })
        .collect();
    let root = repo.path().with_file_name(swapped);
    succeeds(&root, &["bump"]);
    assert_eq!(released(repo.path(), "docs/app.txt"), RELEASED);
}

#[cfg(unix)]
#[test]
fn a_root_behind_a_link_does_not_change_the_check() {
    let link_to = |repo: &Path, dir: &Path| {
        let link = dir.join("link");
        std::os::unix::fs::symlink(repo, &link).unwrap();
        link
    };
    let dir = tempfile::tempdir().unwrap();
    let repo = with_entry("app.txt", "app.txt");
    succeeds(&link_to(repo.path(), dir.path()), &["bump"]);
    assert_eq!(released(repo.path(), "app.txt"), RELEASED);
    if ignores_case() {
        let dir = tempfile::tempdir().unwrap();
        let repo = with_entry("App.txt", "app.txt");
        let message = "cannot update App.txt: Git tracks the file as app.txt";
        assert_stops(&link_to(repo.path(), dir.path()), &[], "app.txt", message);
    }
}

/// The check for links gives the reason.
#[cfg(unix)]
#[test]
fn a_link_with_another_case_is_refused_as_a_link() {
    if !ignores_case() {
        return;
    }
    let repo = with_entry("App.txt", "real.txt");
    std::os::unix::fs::symlink("real.txt", repo.path().join("app.txt")).unwrap();
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "--quiet", "-m", "chore: link"]);
    let message = "cannot update App.txt: symbolic link";
    assert_stops(repo.path(), &[], "real.txt", message);
}
