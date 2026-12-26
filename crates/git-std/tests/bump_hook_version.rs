//! A `pre-bump` hook that removes the version from a version file.

mod version_file_support;

use version_file_support::*;

const MONOREPO: &str = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"a\"\n";
const JSON: &str = "{\"version\": \"1.0.0\"}\n";

/// A repository with `file` and with a hook that runs `command`.
fn with_hook(config: &str, file: &str, content: &str, command: &str) -> tempfile::TempDir {
    let hook = format!("{command}\n");
    repository(&[
        (".git-std.toml", config),
        ("VERSION", "1.0.0\n"),
        (file, content),
        (".githooks/pre-bump.hooks", &hook),
    ])
}

#[test]
fn a_file_without_its_version_after_the_hook_stops_the_bump() {
    let python = "[project]\nversion = \"1.0.0\"\n";
    for (config, file, content, new) in [
        ("", "package.json", JSON, ""),
        ("", "package.json", JSON, "{}"),
        ("", "deno.json", JSON, "{}"),
        ("", "pyproject.toml", python, "[project]"),
        ("", "Cargo.toml", PACKAGE, "[package]"),
        ("", "VERSION", "1.0.0\n", ""),
        (MONOREPO, "a/package.json", JSON, "{}"),
        (MONOREPO, "package.json", JSON, "{}"),
    ] {
        let repo = with_hook(config, file, content, &format!("printf '{new}' > {file}"));
        let path = repo.path();
        let refs = git(path, &["for-each-ref"]);

        let output = std_command(path, &["bump"]);

        assert_eq!(output.status.code(), Some(2), "{file} {new}: {output:?}");
        let error = with_slashes(&text(&output.stderr));
        let message = format!("cannot write {file}: the pre-bump hook removed its version");
        assert!(error.contains(&message), "{error}");
        assert_eq!(git(path, &["for-each-ref"]), refs);
        let status = git(path, &["status", "--porcelain"]);
        assert_eq!(status, format!(" M {file}\n"));
    }
}

#[test]
fn a_hook_can_remove_or_change_a_file() {
    for (file, content, command) in [
        ("package.json", JSON, "rm package.json"),
        (
            "deno.json",
            JSON,
            "printf '{\"version\": \"0.9.0\"}' > deno.json",
        ),
        ("package.json", "{}\n", "printf '' > package.json"),
        ("m/VERSION", "1.0.0\n", "printf '0.9.0' > m/VERSION"),
    ] {
        let repo = with_hook("", file, content, command);
        succeeds(repo.path(), &["bump"]);
    }
}

/// The crate then has the version of the workspace.
#[test]
fn a_hook_can_make_a_crate_inherit_its_version() {
    let hook = "printf '[package]\\nname = \"n\"\\nversion.workspace = true\\n' > n/Cargo.toml\n";
    let repo = repository(&[
        ("Cargo.toml", WORKSPACE),
        ("m/Cargo.toml", INHERITED),
        ("n/Cargo.toml", PACKAGE),
        (".githooks/pre-bump.hooks", hook),
    ]);
    succeeds(repo.path(), &["bump"]);
}

#[test]
fn an_ignored_file_can_lose_its_version() {
    let repo = repository(&[
        (".gitignore", "package.json\n"),
        ("VERSION", "1.0.0\n"),
        ("package.json", JSON),
        (".githooks/pre-bump.hooks", "printf '{}' > package.json\n"),
    ]);
    succeeds(repo.path(), &["bump"]);
}
