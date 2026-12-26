//! `git std bump` finds the version by the structure of a TOML or JSON file, and
//! `git std tag` accepts the release.

mod version_file_support;

use version_file_support::*;

/// Bump the version 1.0.0 in `file` to 1.1.0, and check that nothing else changes.
fn assert_released(files: &[(&str, &str)], file: &str, old: &str) {
    let repo = repository(files);
    let path = repo.path();
    let plan = succeeds(path, &["bump", "--dry-run", "--format", "json"]);

    succeeds(path, &["bump"]);

    let expected = old.replace("1.0.0", "1.1.0");
    assert_eq!(released(path, file), expected, "{file}");
    // `poetry` can write `pyproject.toml`, so the plan has no hash of it.
    if file != "pyproject.toml" {
        assert_exact_hash(path, &plan.stdout, file);
    }
    succeeds(path, &["tag", "HEAD", "--dry-run"]);

    std::fs::write(path.join(file), old).unwrap();
    git(
        path,
        &["commit", "--quiet", "--all", "--amend", "--no-edit"],
    );
    let output = std_command(path, &["tag", "HEAD", "--dry-run"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let error = text(&output.stderr);
    assert!(error.contains("mismatch"), "{error}");
}

#[test]
fn each_toml_form_of_the_version_is_released() {
    for (file, content) in [
        (
            "Cargo.toml",
            "[package] # c\nname = \"x\"\nversion = \"1.0.0\"\n",
        ),
        (
            "Cargo.toml",
            "package.name = \"x\"\npackage.version = \"1.0.0\"\n",
        ),
        (
            "Cargo.toml",
            "package = { name = \"x\", version = \"1.0.0\" }\n",
        ),
        (
            "Cargo.toml",
            "[package]\r\nname = \"x\"\r\nversion = '1.0.0' # c\r\n",
        ),
        (
            "Cargo.toml",
            "\u{feff}[package]\nname = \"x\"\nversion = \"1.0.0\"\n",
        ),
        (
            "pyproject.toml",
            "[project] # c\r\nversion = \"1.0.0\" # c\r\n",
        ),
        ("pyproject.toml", "tool.poetry.version = \"1.0.0\"\n"),
        (
            "project.toml",
            "version-policy = \"strict\"\nversion = '1.0.0' # c\n",
        ),
    ] {
        assert_released(&[(file, content), ("src/lib.rs", "")], file, content);
    }
}

#[test]
fn a_member_with_a_comment_after_its_table_is_released() {
    let member = "[package] # c\nname = \"n\"\nversion = \"1.0.0\"\n";
    let files = [
        ("Cargo.toml", WORKSPACE),
        ("m/Cargo.toml", INHERITED),
        ("m/src/lib.rs", ""),
        ("n/Cargo.toml", member),
        ("n/src/lib.rs", ""),
    ];
    assert_released(&files, "n/Cargo.toml", member);
}

#[test]
fn an_inline_inherited_version_releases_the_version_of_the_workspace() {
    let inherited = "name = \"root\"\nversion = { workspace = true } # inherit\n";
    let root = format!(
        "[workspace]\nmembers = [\"m\"]\n\n[package]\n{inherited}\n\
         [workspace.package]\nversion = \"1.0.0\"\n"
    );
    let member = "[package]\nname = \"m\"\nversion = { workspace = true }\n";
    let files = [
        ("Cargo.toml", root.as_str()),
        ("src/lib.rs", ""),
        ("m/Cargo.toml", member),
        ("m/src/lib.rs", ""),
    ];
    assert_released(&files, "Cargo.toml", &root);
}

const TASK: &str = "\"tasks\": {\"version\": \"deno run v.ts\"}";

#[test]
fn only_the_top_level_version_of_a_json_file_is_released() {
    let content = format!("{{\n  // c\n  {TASK},\n  \"version\": \"1.0.0\",\n}}\n");
    for content in [format!("\u{feff}{content}"), content] {
        for file in ["deno.json", "deno.jsonc", "project.json"] {
            assert_released(&[(file, &content)], file, &content);
        }
    }
}

#[test]
fn a_file_without_a_project_version_stays_unchanged() {
    let json = format!("{{\n  {TASK}\n}}\n");
    for (file, content) in [
        ("deno.json", json.as_str()),
        ("deno.jsonc", &json),
        ("project.json", &json),
        ("project.toml", "version-policy = \"strict\"\n"),
    ] {
        let repo = repository(&[(file, content), ("VERSION", "1.0.0\n")]);
        let path = repo.path();
        let plan = succeeds(path, &["bump", "--dry-run"]);
        assert!(!text(&plan.stderr).contains(file), "{plan:?}");

        succeeds(path, &["bump"]);

        assert_eq!(released(path, file), content, "{file}");
        assert_eq!(released(path, "VERSION"), "1.1.0\n");
        succeeds(path, &["tag", "HEAD", "--dry-run"]);
    }
}

/// Each `project.*` file is read in the format of its name, as it is written.
#[test]
fn only_a_version_that_the_bump_can_write_counts() {
    for (file, content) in [
        ("project.toml", "text = \"\"\"\nversion: 9.9.9\n\"\"\"\n"),
        ("project.json", "{\"x\": {\nversion: \"7.7.7\"\n}}\n"),
        ("project.yaml", "{name: \"x\", version: \"1.0.0\"}\n"),
        ("project.toml", "[[version]]\nname = \"x\"\n"),
    ] {
        let repo = repository(&[(file, content), ("VERSION", "1.0.0\n")]);
        let path = repo.path();
        git(path, &["tag", "--delete", "v1.0.0", "a@1.0.0", "m@1.0.0"]);
        let plan = succeeds(path, &["bump", "--dry-run"]);
        assert!(!text(&plan.stderr).contains(file), "{plan:?}");

        succeeds(path, &["bump"]);

        assert_eq!(released(path, file), content, "{file}");
        assert_eq!(released(path, "VERSION"), "1.1.0\n");
    }
}
