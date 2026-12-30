mod version_file_support;
use std::path::Path;
use version_file_support::*;

fn ignores_case() -> bool {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("a")).unwrap();
    dir.path().join("A").exists()
}

fn listed(path: &str) -> tempfile::TempDir {
    repository(&[
        (
            ".git-std.toml",
            &format!("monorepo = true\n[[packages]]\nname = 'a'\npath = '{path}'\n"),
        ),
        ("a/VERSION", "1.0.0\n"),
    ])
}

fn message(path: &str, name: &str, tracked: &str) -> String {
    format!(
        "the package '{name}' has the path '{path}', but Git tracks the directory as '{tracked}' (write the path as Git tracks it in the workspace list or in [[packages]], or rename the directory)"
    )
}

fn stops(repo: &Path, args: &[&str], expected: &str, code: i32) {
    let state = || {
        (
            git(repo, &["for-each-ref"]),
            git(repo, &["status", "--porcelain"]),
            git(repo, &["rev-parse", "HEAD"]),
        )
    };
    let before = state();
    let output = std_command(repo, args);
    assert_eq!(output.status.code(), Some(code), "{args:?}: {output:?}");
    let printed = text(&output.stderr) + &text(&output.stdout);
    assert!(printed.contains(expected), "{printed}");
    if args.contains(&"json") {
        assert!(printed.contains("GITSTD-BUMP-PLAN"), "{printed}");
        if args[0] == "version" {
            let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
            assert_eq!(json["diagnostics"][0]["severity"], "warning");
        }
    }
    assert_eq!(state(), before);
}

#[test]
fn listed_package_stops_all_bump_and_version_plans() {
    if !ignores_case() {
        return;
    }
    let repo = listed("A");
    let expected = message("A", "a", "a");
    for args in [
        &["bump"][..],
        &["bump", "--dry-run"],
        &["bump", "--package", "a", "--release-as", "patch"],
        &["bump", "--stable"],
        &["bump", "--stable", "--dry-run"],
        &["bump", "--no-commit"],
        &["bump", "--format", "json"],
    ] {
        stops(repo.path(), args, &expected, 2);
    }
    for option in ["--next", "--label"] {
        stops(repo.path(), &["version", option], &expected, 1);
    }
    stops(repo.path(), &["version", "--format", "json"], &expected, 0);
}

#[test]
fn tracked_spelling_counts_after_rename() {
    if !ignores_case() {
        return;
    }
    for path in ["A", "a"] {
        let repo = listed(path);
        std::fs::rename(repo.path().join("a"), repo.path().join("A")).unwrap();
        assert_eq!(git(repo.path(), &["status", "--porcelain"]), "");
        if path == "A" {
            stops(repo.path(), &["bump"], &message("A", "a", "a"), 2);
        } else {
            succeeds(repo.path(), &["bump"]);
            assert_eq!(git(repo.path(), &["show", "HEAD:a/VERSION"]), "1.1.0\n");
        }
    }
}

#[test]
fn dots_and_duplicate_names() {
    if !ignores_case() {
        return;
    }
    let repo = listed("./A/");
    stops(repo.path(), &["bump"], &message("./A/", "a", "a"), 2);
    let repo = listed("A");
    let config = repo.path().join(".git-std.toml");
    let original = std::fs::read_to_string(&config).unwrap();
    std::fs::write(config, original + "[[packages]]\nname = 'a'\npath = 'a'\n").unwrap();
    git(repo.path(), &["commit", "-am", "chore: configure"]);
    stops(repo.path(), &["bump"], &message("A", "a", "a"), 2);
}

fn workspace(deno: bool, pattern: bool) -> tempfile::TempDir {
    let list = if pattern {
        r#"["packages/Core","packages/*"]"#
    } else {
        r#"["packages/Core"]"#
    };
    let (manifest, root, member) = if deno {
        (
            "deno.json",
            format!(
                r#"{{"workspace":{}}}"#,
                list.replace("packages/", "./packages/")
            ),
            r#"{"name":"@s/core"}"#,
        )
    } else {
        (
            "package.json",
            format!(r#"{{"workspaces":{list}}}"#),
            r#"{"name":"core"}"#,
        )
    };
    let repo = repository(&[
        (".git-std.toml", "monorepo = true\n"),
        (manifest, &root),
        (&format!("packages/core/{manifest}"), member),
        ("packages/core/VERSION", "1.0.0\n"),
    ]);
    git(
        repo.path(),
        &[
            "tag",
            if deno { "@s/core@1.0.0" } else { "core@1.0.0" },
            "HEAD~1",
        ],
    );
    std::fs::write(repo.path().join("packages/core/change"), "new").unwrap();
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "-m", "fix: change core"]);
    repo
}

#[test]
fn discovered_package_is_checked() {
    if !ignores_case() {
        return;
    }
    let repo = workspace(false, false);
    stops(
        repo.path(),
        &["bump", "--dry-run"],
        &message("packages/Core", "core", "packages/core"),
        2,
    );
}

#[test]
fn workspace_spellings_release_once() {
    if !ignores_case() {
        return;
    }
    for deno in [false, true] {
        let repo = workspace(deno, true);
        let output = succeeds(repo.path(), &["bump", "--dry-run"]);
        let printed = text(&output.stderr);
        let name = if deno { "@s/core" } else { "core" };
        assert_eq!(
            printed.matches(&format!("{name}: 1.0.0")).count(),
            1,
            "{printed}"
        );
        succeeds(repo.path(), &["bump", "--no-tag"]);
        assert_eq!(released(repo.path(), "packages/core/VERSION"), "1.0.1\n");
        succeeds(repo.path(), &["tag", "HEAD", "--dry-run"]);
    }
}

#[test]
fn directory_without_tracked_files() {
    let repo = repository(&[
        (
            ".git-std.toml",
            "monorepo = true\n[[packages]]\nname = 'pkg'\npath = 'Pkg'\n",
        ),
        (".gitignore", "Pkg/\n"),
    ]);
    std::fs::create_dir(repo.path().join("Pkg")).unwrap();
    std::fs::write(repo.path().join("Pkg/ignored"), "ignored").unwrap();
    succeeds(repo.path(), &["bump", "--dry-run"]);
}

#[test]
fn separate_or_missing_directory() {
    if ignores_case() {
        return;
    }
    let repo = repository(&[
        (
            ".git-std.toml",
            "monorepo = true\n[[packages]]\nname = 'pkg'\npath = 'Pkg'\n",
        ),
        ("pkg/VERSION", "1.0.0\n"),
        (".gitignore", "Pkg/\n"),
    ]);
    let output = succeeds(repo.path(), &["bump", "--dry-run"]);
    let plan = text(&output.stderr);
    assert!(
        plan.contains("Root:") && !plan.contains("Packages:"),
        "{plan}"
    );
    std::fs::create_dir(repo.path().join("Pkg")).unwrap();
    std::fs::write(repo.path().join("Pkg/ignored"), "ignored").unwrap();
    let output = succeeds(repo.path(), &["bump", "--dry-run"]);
    let plan = text(&output.stderr);
    assert!(
        plan.contains("Root:") && !plan.contains("Packages:"),
        "{plan}"
    );
}

#[test]
fn unicode_and_parent_components_keep_valid_paths() {
    // The first path has the letter e and a combining accent.
    for (path, tracked) in [("cafe\u{301}", "caf\u{e9}"), ("m/../a", "a")] {
        let config = format!("monorepo = true\n[[packages]]\nname = 'a'\npath = '{path}'\n");
        let repo = repository(&[
            (".git-std.toml", &config),
            (&format!("{tracked}/VERSION"), "1.0.0\n"),
        ]);
        succeeds(repo.path(), &["bump"]);
    }
}

#[cfg(unix)]
#[test]
fn linked_package_without_new_commits_allows_release() {
    let repo = repository(&[
        (
            ".git-std.toml",
            "monorepo = true\n[[packages]]\nname = 'linked'\npath = 'link/pkg'\n",
        ),
        ("target/pkg/VERSION", "1.0.0\n"),
        (".gitignore", "/link\n"),
    ]);
    std::os::unix::fs::symlink("target", repo.path().join("link")).unwrap();
    succeeds(repo.path(), &["bump"]);
}

/// Where the names stay apart, the link is another path than its target.
#[cfg(unix)]
#[test]
fn a_link_with_another_case_is_not_the_package() {
    if ignores_case() {
        return;
    }
    let repo = repository(&[
        (
            ".git-std.toml",
            "monorepo = true\n[[packages]]\nname = 'pkg'\npath = 'Mods/pkg'\n",
        ),
        ("mods/pkg/VERSION", "1.0.0\n"),
        (".gitignore", "/Mods\n"),
    ]);
    std::os::unix::fs::symlink("mods", repo.path().join("Mods")).unwrap();
    succeeds(repo.path(), &["bump", "--dry-run"]);
}

#[test]
fn wrong_case_package_without_new_commits_stops() {
    if !ignores_case() {
        return;
    }
    let repo = repository(&[
        (
            ".git-std.toml",
            "monorepo = true\n[[packages]]\nname = 'pkg'\npath = 'Pkg'\n",
        ),
        ("pkg/VERSION", "1.0.0\n"),
    ]);
    stops(
        repo.path(),
        &["bump", "--dry-run"],
        &message("Pkg", "pkg", "pkg"),
        2,
    );
}

#[test]
fn single_project_does_not_check_package_paths() {
    let repo = repository(&[
        (".git-std.toml", "[[packages]]\nname = 'a'\npath = 'A'\n"),
        ("a/VERSION", "1.0.0\n"),
    ]);
    succeeds(repo.path(), &["bump", "--dry-run"]);
}

/// Where the names stay apart, a tracked link is not the directory of the package.
#[cfg(unix)]
#[test]
fn a_tracked_link_with_another_case_is_not_the_package() {
    if ignores_case() {
        return;
    }
    let repo = repository(&[
        (
            ".git-std.toml",
            "monorepo = true\n[[packages]]\nname = 'pkg'\npath = 'pkg'\n",
        ),
        (".gitignore", "/pkg/\n"),
    ]);
    let path = repo.path();
    std::fs::create_dir(path.join("pkg")).unwrap();
    std::fs::write(path.join("pkg/VERSION"), "1.0.0\n").unwrap();
    std::os::unix::fs::symlink("pkg", path.join("Pkg")).unwrap();
    git(path, &["add", "Pkg"]);
    git(path, &["commit", "-m", "chore: add a link"]);
    succeeds(path, &["bump", "--dry-run"]);
}
