//! Path matching for version files.
use super::path_search::search;
#[cfg(unix)]
use std::os::unix::fs::symlink;
use std::path::Path;

fn tree(entries: &[&str]) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    for entry in entries {
        let path = root.path().join(entry);
        if entry.ends_with('/') {
            std::fs::create_dir_all(path).unwrap();
        } else {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "").unwrap();
        }
    }
    root
}

fn files(root: &Path, pattern: &str) -> Vec<String> {
    search(root, pattern)
        .unwrap()
        .into_iter()
        .map(|path| path.to_string_lossy().replace('\\', "/"))
        .collect()
}

#[test]
fn recursive_names_match_zero_or_more_directories() {
    let all = [
        "skills/SKILL.md",
        "skills/a/SKILL.md",
        "skills/a/b/SKILL.md",
    ];
    let other = "skills/a/other.md";
    let repo = tree(&[all[0], all[1], all[2], other]);
    let root = repo.path();
    for pattern in ["skills/**/SKILL.md", "skills/**/**/SKILL.md", "**/SKILL.md"] {
        assert_eq!(files(root, pattern), all);
    }
    assert_eq!(files(root, "skills/a/**/*"), [all[1], all[2], other]);
    assert_eq!(files(root, "skills/*/SKILL.md"), [all[1]]);
}

#[test]
fn question_marks_and_character_classes_match_one_character() {
    let repo = tree(&["v1.txt", "v10.txt"]);
    for pattern in ["v?.txt", "v[0-9].txt"] {
        assert_eq!(files(repo.path(), pattern), ["v1.txt"], "{pattern}");
    }
}

#[test]
fn wildcards_distinguish_letter_case() {
    let repo = tree(&["skills/a/SKILL.md"]);
    for pattern in ["skills/*/*.MD", "S*/a/SKILL.md"] {
        assert!(files(repo.path(), pattern).is_empty(), "{pattern}");
    }
}

#[test]
fn only_lowercase_node_modules_is_excluded_from_wildcards() {
    let repo = tree(&["node_modules/"]);
    let root = repo.path();
    if root.join("Node_Modules").try_exists().unwrap() {
        // This file system treats both spellings as the same directory.
        return;
    }
    let file = "Node_Modules/v.txt";
    std::fs::create_dir(root.join("Node_Modules")).unwrap();
    std::fs::write(root.join(file), "").unwrap();
    for pattern in ["*/v.txt", "**/v.txt"] {
        assert_eq!(files(root, pattern), [file], "{pattern}");
    }
}

#[test]
fn empty_and_dot_names_leave_result_paths_unchanged() {
    let paths = ["skills/SKILL.md", "skills/a/SKILL.md"];
    let repo = tree(&paths);
    let root = repo.path();
    let expected = files(root, "skills/**/SKILL.md");
    assert_eq!(expected, paths);
    for pattern in [
        "skills/**//SKILL.md",
        "skills/**/./SKILL.md",
        "skills/./**/SKILL.md",
    ] {
        assert_eq!(files(root, pattern), expected, "{pattern}");
    }
}

#[test]
fn final_recursive_name_matches_no_files() {
    let repo = tree(&["skills/a/b/SKILL.md", "skills/SKILL.md"]);
    let root = repo.path();
    assert!(files(root, "skills/**").is_empty());
}

#[test]
fn wildcards_match_hidden_names_but_never_dot_or_dot_dot() {
    let outer = tree(&["v.txt", "repo/v.txt", "repo/.h/v.txt", "repo/x/.h/v.txt"]);
    let root = outer.path().join("repo");
    for pattern in [".*/v.txt", "*/v.txt"] {
        assert_eq!(files(&root, pattern), [".h/v.txt"]);
    }
    assert_eq!(
        files(&root, "**/v.txt"),
        [".h/v.txt", "v.txt", "x/.h/v.txt"]
    );
    assert_eq!(files(&root, "../*.txt"), ["../v.txt"]);
}

#[test]
fn only_fixed_names_match_node_modules() {
    let source = "packages/a/v.txt";
    let installed = "packages/a/node_modules/dep/v.txt";
    let repo = tree(&[
        source,
        installed,
        "packages/a/node_modules/dep/node_modules/deep/v.txt",
        "packages/node_modules/m/v.txt",
    ]);
    let root = repo.path();
    for pattern in ["packages/*", "packages/**"] {
        assert_eq!(files(root, &format!("{pattern}/v.txt")), [source]);
    }
    for pattern in ["packages/*/*/*/v.txt", "packages/n*/m/v.txt"] {
        assert!(files(root, pattern).is_empty());
    }
    for pattern in [
        "packages/*/node_modules/*/v.txt",
        "packages/**/node_modules/dep/v.txt",
        "packages/a/node_modules/**/v.txt",
    ] {
        assert_eq!(files(root, pattern), [installed]);
    }
}

#[test]
fn fixed_paths_preserve_spelling_and_filter_by_type() {
    let file = "skills/a/SKILL.md";
    let repo = tree(&[file]);
    let root = repo.path();
    for pattern in [file, "./skills//a/SKILL.md"] {
        assert_eq!(files(root, pattern), [file]);
    }
    for pattern in [
        "skills/a/NONE.md",
        "skills/a",
        "skills/*/",
        "skills/a/*/",
        ".",
    ] {
        assert!(files(root, pattern).is_empty());
    }
}

#[test]
fn fixed_names_immediately_after_recursion_require_exact_case() {
    let file = "skills/a/sub/SKILL.md";
    let repo = tree(&[file]);
    let root = repo.path();
    assert!(files(root, "skills/**/skill.md").is_empty());
    assert!(files(root, "skills/**/SUB/SKILL.md").is_empty());
    assert_eq!(files(root, "skills/**/sub/SKILL.md"), [file]);
    if root.join("SKILLS").exists() {
        assert_eq!(
            files(root, "skills/*/SUB/skill.md"),
            ["skills/a/SUB/skill.md"]
        );
        assert_eq!(
            files(root, "skills/**/sub/skill.md"),
            ["skills/a/sub/skill.md"]
        );
    }
}

#[test]
fn invalid_patterns_report_the_error_in_the_whole_pattern() {
    let repo = tree(&["skills/a/x"]);
    for pattern in ["skills/[/x", "skills/a**/x", "skills/***/x"] {
        let error = search(repo.path(), pattern).unwrap_err();
        assert_eq!(
            error.to_string(),
            glob::Pattern::new(pattern).unwrap_err().to_string()
        );
    }
}

#[cfg(unix)]
#[test]
fn recursion_skips_directory_links() {
    let real = ["packages/a/v.txt", "packages/b/v.txt"];
    let repo = tree(&[real[0], real[1], "ext/c/v.txt"]);
    let root = repo.path();
    for (target, link) in [
        ("../b", "a/peer"),
        ("../a", "b/peer"),
        ("../ext/c", "c"),
        ("../ext/none", "broken"),
    ] {
        symlink(target, root.join("packages").join(link)).unwrap();
    }
    assert_eq!(files(root, "packages/**/v.txt"), real);
    assert_eq!(files(root, "**/v.txt"), ["ext/c/v.txt", real[0], real[1]]);
}

#[cfg(unix)]
#[test]
fn fixed_and_wildcard_names_follow_directory_links() {
    let repo = tree(&["docs/v2/v.txt", "docs/v2/sub/v.txt"]);
    let root = repo.path();
    symlink("v2", root.join("docs/latest")).unwrap();
    let linked = "docs/latest/v.txt";
    assert_eq!(files(root, "docs/*/v.txt"), [linked, "docs/v2/v.txt"]);
    for pattern in ["docs/latest/*.txt", "docs/**/latest/v.txt"] {
        assert_eq!(files(root, pattern), [linked]);
    }
    for pattern in ["docs/latest/**/v.txt", "docs/l*/**/v.txt"] {
        assert_eq!(files(root, pattern), ["docs/latest/sub/v.txt", linked]);
    }
}

#[cfg(unix)]
#[test]
fn file_links_match_only_with_an_existing_target() {
    let repo = tree(&["AGENTS.md", "docs/"]);
    let root = repo.path();
    symlink("AGENTS.md", root.join("CLAUDE.md")).unwrap();
    symlink("none.md", root.join("BROKEN.md")).unwrap();
    symlink("../AGENTS.md", root.join("docs/LINK.md")).unwrap();
    assert_eq!(files(root, "*.md"), ["AGENTS.md", "CLAUDE.md"]);
    assert_eq!(
        files(root, "**/*.md"),
        ["AGENTS.md", "CLAUDE.md", "docs/LINK.md"]
    );
}

#[cfg(unix)]
#[test]
fn fixed_lookup_works_when_listing_is_denied() {
    use std::os::unix::fs::PermissionsExt;
    let repo = tree(&["a/closed/v.txt", "a/open/v.txt"]);
    let closed = repo.path().join("a/closed");
    let original = closed.metadata().unwrap().permissions();
    std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o311)).unwrap();
    let can_list = std::fs::read_dir(&closed).is_ok();
    let recursive = files(repo.path(), "a/**/v.txt");
    let fixed = files(repo.path(), "a/*/v.txt");
    std::fs::set_permissions(&closed, original).unwrap();
    assert_eq!(fixed, ["a/closed/v.txt", "a/open/v.txt"]);
    if !can_list {
        assert_eq!(recursive, ["a/open/v.txt"]);
    }
}

#[test]
fn an_absolute_pattern_matches_only_below_the_root() {
    let outer = tree(&["repo/docs/v.txt", "other/docs/v.txt"]);
    let outer = outer.path().canonicalize().unwrap();
    let root = outer.join("repo");
    let inside = format!("{}/docs/*.txt", root.display());
    let both = format!("{}/*/docs/v.txt", outer.display());
    let outside = format!("{}/other/docs/*.txt", outer.display());
    assert_eq!(files(&root, &inside), ["docs/v.txt"]);
    assert_eq!(files(&root, &both), ["docs/v.txt"]);
    assert!(files(&root, &outside).is_empty());
    #[cfg(unix)]
    assert!(files(&root, "/docs/*.txt").is_empty());
}
