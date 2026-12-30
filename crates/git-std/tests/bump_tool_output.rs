//! The output of a bump in which npm or poetry writes the version.
//!
//! Programs in place of these tools write the version and succeed.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use assert_cmd::Command;

const PACKAGE: &str = "{\n  \"name\": \"a\",\n  \"version\": \"1.0.0\"\n}\n";
const PYPROJECT: &str = "[project]\nname = \"a\"\nversion = \"1.0.0\"\n";
const ENTRY: &str = "[[version_files]]\npath = \"package.json\"\n\
    regex = '\"version\": \"([^\"]+)\"'\n";

fn git(path: &Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .current_dir(path)
        .output()
        .unwrap();
    assert!(output.status.success(), "{args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap()
}

/// A repository with `files`, the release `v1.0.0` and one new feature.
fn repository(files: &[(&str, &str)]) -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    let path = repo.path();
    git(path, &["init", "--quiet"]);
    git(path, &["config", "user.name", "Test"]);
    git(path, &["config", "user.email", "test@test.com"]);
    git(path, &["config", "core.excludesFile", "/dev/null"]);
    for (name, content) in files {
        std::fs::write(path.join(name), content).unwrap();
    }
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", "chore: initialize"]);
    git(path, &["tag", "v1.0.0"]);
    std::fs::write(path.join("change"), "new\n").unwrap();
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", "feat: add"]);
    repo
}

/// Run the bump with the stand-ins. Returns its standard output and error.
fn bump(repo: &Path, args: &[&str]) -> (String, String) {
    // `npm version <new> ...` and `poetry version <new>`.
    let writes = |manifest: &str| {
        format!(
            "[ \"$1\" = version ] || exit 0\n\
             sed \"s/1\\.0\\.0/$2/\" {manifest} > manifest.new && mv manifest.new {manifest}\n"
        )
    };
    let (npm, poetry) = (writes("package.json"), writes("pyproject.toml"));
    bump_with(repo, args, &[("npm", &npm), ("poetry", &poetry)])
}

/// Run the bump with a shell script in place of each tool.
fn bump_with(repo: &Path, args: &[&str], stand_ins: &[(&str, &str)]) -> (String, String) {
    let tools = tempfile::tempdir().unwrap();
    for (tool, body) in stand_ins {
        let file = tools.path().join(tool);
        let script = format!("#!/bin/sh\n{body}");
        std::fs::write(&file, script).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let path = std::env::var_os("PATH").unwrap();
    let paths = std::iter::once(tools.path().to_path_buf()).chain(std::env::split_paths(&path));
    let output = Command::cargo_bin("git-std")
        .unwrap()
        .arg("bump")
        .args(args)
        .env("PATH", std::env::join_paths(paths).unwrap())
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .current_dir(repo)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    (
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

/// The cases: the files of the repository and the manifest that the tool writes. In the
/// last case, an entry lists this manifest too.
fn cases() -> [(Vec<(&'static str, &'static str)>, &'static str); 3] {
    [
        (vec![("package.json", PACKAGE)], "package.json"),
        (
            vec![("pyproject.toml", PYPROJECT), ("poetry.lock", "\n")],
            "pyproject.toml",
        ),
        (
            vec![("package.json", PACKAGE), (".git-std.toml", ENTRY)],
            "package.json",
        ),
    ]
}

#[test]
fn the_json_output_names_the_manifest_once() {
    for (files, manifest) in cases() {
        let repo = repository(&files);

        let (stdout, _) = bump(repo.path(), &["--format", "json"]);

        let result: serde_json::Value = serde_json::from_str(&stdout).unwrap();
        let expected = serde_json::json!([
            { "path": manifest, "old_version": "1.0.0", "new_version": "1.1.0" }
        ]);
        assert_eq!(result["updated_files"], expected, "{files:?}");
        assert_eq!(git(repo.path(), &["status", "--porcelain"]), "");
    }
}

#[test]
fn the_text_output_names_the_manifest_once() {
    for (files, manifest) in cases() {
        let repo = repository(&files);

        let (_, printed) = bump(repo.path(), &["--skip-changelog"]);

        let lines: Vec<&str> = printed.lines().filter(|l| l.contains(manifest)).collect();
        assert!(printed.contains("Updated:"), "{printed}");
        assert_eq!(lines.len(), 1, "{printed}");
        assert!(lines[0].ends_with("1.0.0 \u{2192} 1.1.0"), "{printed}");
    }
}

/// npm and yarn add a version to a `package.json` without one.
#[test]
fn a_tool_does_not_run_for_a_manifest_without_a_version() {
    let package = "{\n  \"name\": \"a\"\n}\n";
    let add = "echo \"$@\" >> ../tool.log\n[ \"$1\" = version ] || exit 0\n\
        echo '{ \"version\": \"9.9.9\" }' > package.json\n";
    for lock in ["package-lock.json", "yarn.lock"] {
        let dir = tempfile::tempdir().unwrap();
        let files = [
            ("VERSION", "1.0.0\n"),
            ("package.json", package),
            (lock, "{}\n"),
        ];
        let repo = repository(&files);
        // The log of the stand-ins is next to the repository.
        let path = dir.path().join("repo");
        std::fs::rename(repo.path(), &path).unwrap();
        let tools = [("npm", add), ("yarn", add)];

        let (plan, _) = bump_with(&path, &["--dry-run", "--format", "json"], &tools);
        let (_, printed) = bump_with(&path, &["--skip-changelog"], &tools);

        let plan: serde_json::Value = serde_json::from_str(&plan).unwrap();
        assert_eq!(plan["updated_files"][0]["path"], "VERSION", "{plan}");
        assert_eq!(plan["updated_files"].as_array().unwrap().len(), 1, "{plan}");
        assert_eq!(plan["synced_locks"], serde_json::json!([]), "{plan}");
        assert!(!printed.contains(lock), "{printed}");
        assert!(!printed.contains("package.json"), "{printed}");
        assert!(!dir.path().join("tool.log").exists());
        let released = git(&path, &["show", "--name-only", "--format=", "HEAD"]);
        assert_eq!(released, "VERSION\n");
        assert_eq!(git(&path, &["status", "--porcelain"]), "");
    }
}

#[test]
fn non_utf8_manifest_without_version_is_untouched() {
    for prefix in ["", "a/"] {
        let config = if prefix.is_empty() {
            "monorepo = false\n"
        } else {
            "monorepo = true\n[[packages]]\nname = 'a'\npath = 'a'\n"
        };
        let repo = repository(&[(".git-std.toml", config)]);
        let path = repo.path();
        let package = format!("{prefix}package.json");
        let version = format!("{prefix}VERSION");
        std::fs::create_dir_all(path.join(prefix)).unwrap();
        let bytes = b"{\"name\": \"caf\xe9\"}\n";
        std::fs::write(path.join(&package), bytes).unwrap();
        std::fs::write(path.join(&version), "1.0.0\n").unwrap();
        git(path, &["add", "."]);
        git(path, &["commit", "-m", "feat: add manifest"]);
        let tools = [(
            "npm",
            "[ \"$1\" = version ] || exit 0\necho '{\"version\":\"9.9.9\"}' > package.json\n",
        )];
        bump_with(path, &["--skip-changelog"], &tools);
        assert_eq!(std::fs::read(path.join(&package)).unwrap(), bytes);
        assert_eq!(
            git(path, &["show", "--name-only", "--format=", "HEAD"]),
            format!("{version}\n")
        );
    }
}

/// npm reads a manifest with a byte order mark, which some Windows editors write.
#[test]
fn a_tool_runs_for_a_manifest_that_starts_with_a_byte_order_mark() {
    let repo = repository(&[
        ("package.json", "\u{feff}{\"version\": \"1.0.0\"}\n"),
        ("package-lock.json", "{}\n"),
    ]);
    let npm = "[ \"$1\" = version ] || exit 0\n\
        printf '{\"version\": \"%s\"}\\n' \"$2\" > package.json\n";
    let tools = [("npm", npm)];

    let (plan, _) = bump_with(repo.path(), &["--dry-run", "--format", "json"], &tools);
    bump_with(repo.path(), &["--skip-changelog"], &tools);

    let plan: serde_json::Value = serde_json::from_str(&plan).unwrap();
    let locks = serde_json::json!(["package-lock.json"]);
    assert_eq!(plan["synced_locks"], locks, "{plan}");
    let released = git(repo.path(), &["show", "HEAD:package.json"]);
    assert_eq!(released, "{\"version\": \"1.1.0\"}\n");
}

/// An entry in `version_files` still syncs the lock file, and the plan says so.
#[test]
fn the_plan_has_the_lock_file_that_an_entry_syncs() {
    let config = "[[version_files]]\npath = \"app.txt\"\nregex = 'version (\\S+)'\n";
    let repo = repository(&[
        (".git-std.toml", config),
        ("app.txt", "version 1.0.0\n"),
        ("package.json", "{}\n"),
        ("package-lock.json", "{}\n"),
    ]);
    let tools = [("npm", "echo synced >> package-lock.json\n")];

    let (plan, _) = bump_with(repo.path(), &["--dry-run", "--format", "json"], &tools);
    let (result, _) = bump_with(repo.path(), &["--format", "json"], &tools);

    for output in [plan, result] {
        let output: serde_json::Value = serde_json::from_str(&output).unwrap();
        let expected = serde_json::json!(["package-lock.json"]);
        assert_eq!(output["synced_locks"], expected, "{output}");
    }
}

#[test]
fn a_tool_that_writes_and_then_fails_keeps_the_old_version_in_the_output() {
    for (files, manifest) in [&cases()[0], &cases()[1]] {
        let fails = format!(
            "[ \"$1\" = version ] || exit 0\n\
             sed \"s/1\\.0\\.0/$2/\" {manifest} > manifest.new && mv manifest.new {manifest}\nexit 1\n"
        );
        let tools = [("npm", fails.as_str()), ("poetry", fails.as_str())];
        let repo = repository(files);
        let (stdout, _) = bump_with(repo.path(), &["--format", "json"], &tools);
        let result: serde_json::Value = serde_json::from_str(&stdout).unwrap();
        let expected = serde_json::json!([
            { "path": manifest, "old_version": "1.0.0", "new_version": "1.1.0" }
        ]);
        assert_eq!(result["updated_files"], expected, "{files:?}");

        let repo = repository(files);
        let (_, printed) = bump_with(repo.path(), &["--skip-changelog"], &tools);
        // Without the warning, which has the name too.
        let is_update = |line: &&str| line.trim_start().starts_with(manifest);
        let lines: Vec<&str> = printed.lines().filter(is_update).collect();
        assert_eq!(lines.len(), 1, "{printed}");
        assert!(lines[0].ends_with("1.0.0 \u{2192} 1.1.0"), "{printed}");
    }
}

/// The other files stay in the list, in their order.
#[test]
fn the_output_keeps_the_files_after_a_manifest_of_a_tool() {
    let config = "[[version_files]]\npath = \"app.txt\"\nregex = 'version (\\S+)'\n";
    let repo = repository(&[
        (".git-std.toml", config),
        ("VERSION", "1.0.0\n"),
        ("app.txt", "version 1.0.0\n"),
        ("package.json", PACKAGE),
    ]);

    let (stdout, _) = bump(repo.path(), &["--format", "json"]);

    let result: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    let updated = |path: &str| serde_json::json!({ "path": path, "old_version": "1.0.0", "new_version": "1.1.0" });
    let expected = ["package.json", "VERSION", "app.txt"].map(updated);
    assert_eq!(result["updated_files"], serde_json::json!(expected));
}

/// No tool writes `project.toml`, so the entry for its second field keeps its own row.
#[test]
fn an_entry_for_another_field_of_a_file_that_no_tool_writes_keeps_its_row() {
    let project = "name = \"a\"\nversion = \"1.0.0\"\nshown = \"0.9.0\"\n";
    let entry = "[[version_files]]\npath = \"project.toml\"\nregex = 'shown = \"([^\"]+)\"'\n";
    let repo = repository(&[("project.toml", project), (".git-std.toml", entry)]);

    let (stdout, _) = bump(repo.path(), &["--format", "json"]);

    let result: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    let expected = serde_json::json!([
        { "path": "project.toml", "old_version": "1.0.0", "new_version": "1.1.0" },
        { "path": "project.toml", "old_version": "0.9.0", "new_version": "1.1.0" }
    ]);
    assert_eq!(result["updated_files"], expected, "{result}");
    let released = git(repo.path(), &["show", "HEAD:project.toml"]);
    assert_eq!(
        released,
        project.replace("1.0.0", "1.1.0").replace("0.9.0", "1.1.0")
    );
}
