//! `version_files` entries whose `regex` cannot find a version in any file.

mod version_file_support;

use version_file_support::*;

const NO_GROUP: &str = "regex must contain at least one capture group";

fn entry(path: &str, regex: &str) -> String {
    format!("[[version_files]]\npath = '{path}'\nregex = '{regex}'\n")
}

fn package(name: &str, path: &str, regex: &str) -> String {
    let entry = entry(path, regex).replace("version_files", "packages.version_files");
    format!("[[packages]]\nname = '{name}'\npath = '{name}'\n{entry}")
}

fn message(owner: &str, path: &str, regex: &str, cause: &str) -> String {
    format!(
        ".git-std.toml must be corrected: version_files entry{owner} with path '{path}' \
         and regex '{regex}': invalid regex: {cause}"
    )
}

fn assert_refuses_entry(repo: &std::path::Path, expected: &str) {
    assert_stops_with(repo, ".git-std.toml", "GITSTD-IO-READ", expected);
}

#[test]
fn an_entry_of_the_project_stops_the_bump() {
    let not_closed = "regex parse error:\n    app (.*\n        ^\nerror: unclosed group";
    for (path, regex, cause) in [
        ("app.txt", "app .*", NO_GROUP),
        ("app.txt", "app (?:.*)", NO_GROUP),
        ("app.txt", "", NO_GROUP),
        ("app.txt", "app (.*", not_closed),
        ("gone.txt", "app .*", NO_GROUP),
        ("gone/*.txt", "app .*", NO_GROUP),
    ] {
        let config = entry("VERSION", "(.*)") + &entry(path, regex);
        let files = [
            (".git-std.toml", &*config),
            ("VERSION", "1.0.0\n"),
            ("app.txt", "app 1.0.0\n"),
        ];
        let repo = repository(&files);
        assert_refuses_entry(repo.path(), &message("", path, regex, cause));
    }
}

/// `a` is released and `n` is not. Without `monorepo`, the bump ignores the packages.
#[test]
fn an_entry_of_a_package_stops_the_bump() {
    for (monorepo, name) in [(true, "a"), (true, "n"), (false, "a")] {
        for path in ["app.txt", "gone.txt"] {
            let config = format!("monorepo = {monorepo}\n") + &package(name, path, "app .*");
            let files = [
                (".git-std.toml", &*config),
                ("VERSION", "1.0.0\n"),
                ("a/app.txt", "app 1.0.0\n"),
                ("n/app.txt", "app 1.0.0\n"),
            ];
            let repo = repository(&files);
            let owner = format!(" of package '{name}'");
            assert_refuses_entry(repo.path(), &message(&owner, path, "app .*", NO_GROUP));
        }
    }
}

#[test]
fn the_entry_is_named_before_any_other_reason_to_stop() {
    let config = entry("app.txt", "app .*");
    let files = [
        (".git-std.toml", &*config),
        ("deno.json", "{\"version\": \"1.0.0\""),
        ("app.txt", "app 1.0.0\n"),
    ];
    let repo = repository(&files);
    git(repo.path(), &["checkout", "--quiet", "--orphan", "other"]);
    git(repo.path(), &["commit", "--quiet", "-m", "feat: other"]);
    git(repo.path(), &["tag", "v1.1.0"]);
    git(repo.path(), &["checkout", "--quiet", "main"]);
    std::fs::write(repo.path().join("not-committed"), "new").unwrap();

    assert_refuses_entry(repo.path(), &message("", "app.txt", "app .*", NO_GROUP));
}

#[test]
fn an_entry_without_a_match_or_with_a_missing_key_does_not_stop_the_bump() {
    let config = entry("app.txt", "other (.*)")
        + "[[version_files]]\npath = 'app.txt'\n[[version_files]]\nregex = 'app .*'\n";
    let files = [
        (".git-std.toml", &*config),
        ("VERSION", "1.0.0\n"),
        ("app.txt", "app 1.0.0\n"),
    ];
    let repo = repository(&files);

    let output = succeeds(repo.path(), &["bump"]);

    let error = text(&output.stderr);
    assert!(error.contains("pattern did not match"), "{error}");
    assert_eq!(released(repo.path(), "VERSION"), "1.1.0\n");
}

#[test]
fn the_other_commands_accept_the_entry() {
    let config = entry("app.txt", "app .*");
    let repo = repository(&[(".git-std.toml", &config)]);
    std::fs::write(repo.path().join("a/new"), "new").unwrap();
    git(repo.path(), &["add", "."]);

    for args in [
        &["lint", "feat: add"][..],
        &["changelog"],
        &["commit", "--type", "fix", "--message", "correct"],
        &["--context"],
    ] {
        succeeds(repo.path(), args);
    }
}

/// A squash merge brought the release 1.1.0 to the branch without its tag.
#[test]
fn the_version_command_names_the_entry() {
    for (regex, is_valid) in [("app (.*)", true), ("app .*", false)] {
        let config = entry("app.txt", regex);
        let files = [(".git-std.toml", &*config), ("app.txt", "app 1.1.0\n")];
        let repo = repository(&files);
        git(repo.path(), &["checkout", "--quiet", "-b", "release"]);
        let args = ["commit", "--quiet", "--allow-empty", "-m", "chore: release"];
        git(repo.path(), &args);
        git(repo.path(), &["tag", "v1.1.0"]);
        git(repo.path(), &["checkout", "--quiet", "main"]);

        if is_valid {
            let output = succeeds(repo.path(), &["version"]);
            assert_eq!(text(&output.stdout), "1.1.0\n");
            continue;
        }
        let expected = message("", "app.txt", regex, NO_GROUP);
        let output = std_command(repo.path(), &["version"]);
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        assert_eq!(text(&output.stdout), "");
        assert_eq!(text(&output.stderr), format!("error: {expected}\n"));
        let output = std_command(repo.path(), &["version", "--format", "json"]);
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        let document: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(document["diagnostics"][0]["code"], "GITSTD-IO-READ");
        assert_eq!(document["diagnostics"][0]["message"], *expected);
    }
}

#[test]
fn an_entry_stops_a_bump_with_calver() {
    let config = "scheme = 'calver'\n".to_string() + &entry("app.txt", "app .*");
    let repo = repository(&[(".git-std.toml", &config), ("VERSION", "2026.1.0\n")]);
    git(repo.path(), &["tag", "v2026.1.0"]);
    let expected = message("", "app.txt", "app .*", NO_GROUP);
    let refs = git(repo.path(), &["for-each-ref"]);

    for args in [&["bump"][..], &["bump", "--dry-run"]] {
        let output = std_command(repo.path(), args);

        assert_eq!(output.status.code(), Some(2), "{args:?}: {output:?}");
        assert_eq!(text(&output.stderr), format!("error: {expected}\n"));
        assert_eq!(git(repo.path(), &["status", "--porcelain"]), "");
        assert_eq!(git(repo.path(), &["for-each-ref"]), refs);
    }
}

/// With calver, the version comes only from the tags.
#[test]
fn the_version_command_accepts_the_entry_with_calver() {
    let config = "scheme = 'calver'\n".to_string() + &entry("app.txt", "app .*");
    let repo = repository(&[(".git-std.toml", &config)]);
    git(repo.path(), &["tag", "v2026.1.0"]);

    let output = succeeds(repo.path(), &["version"]);

    assert_eq!(text(&output.stdout), "2026.1.0\n");
}
