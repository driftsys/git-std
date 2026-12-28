//! An unknown key in `.git-std.toml` stops `bump` before any change. The other
//! commands that read the file print one warning on stderr and go on, with the
//! same standard output as without the key. `doctor` reports the key as a hint.
//! For `git std tag`, see `tag_config_unreadable.rs`.

mod config_support;

use config_support::*;
use std::fs;
use std::path::Path;

const VALID: &str = "strict = true\ntypes = [\"feat\", \"fix\"]\n";

/// A repository whose configuration is `VALID` and `addition`.
fn repository_with(addition: &str) -> tempfile::TempDir {
    let dir = repository();
    write_config(dir.path(), addition);
    dir
}

fn write_config(dir: &Path, addition: &str) {
    fs::write(dir.join(".git-std.toml"), format!("{VALID}{addition}")).unwrap();
}

/// The unknown keys of the tests: the text to add to the file without the key,
/// the line of the key, and the path that a message must name.
const UNKNOWN: &[(&str, &str, &str)] = &[
    ("", "tag_prefx = \"rel-\"\n", "tag_prefx"),
    (
        "[versioning]\n",
        "tag_prefx = \"rel-\"\n",
        "versioning.tag_prefx",
    ),
    (
        "[[packages]]\nname = \"a\"\npath = \"a\"\n",
        "nmae = \"b\"\n",
        "packages[1].nmae",
    ),
];

/// `args` succeeds with one warning that names the file and the key, and
/// writes the same standard output as without the key.
fn assert_warns(args: &[&str]) {
    for (known, unknown, key) in UNKNOWN {
        let dir = repository_with(known);
        let expected = git_std(dir.path(), args);
        assert!(expected.status.success(), "{args:?}: {expected:?}");
        assert_eq!(text(&expected.stderr).matches("warning:").count(), 0);

        write_config(dir.path(), &format!("{known}{unknown}"));
        let output = git_std(dir.path(), args);
        let stderr = text(&output.stderr);
        assert!(output.status.success(), "{key} {args:?}: {stderr}");
        assert_eq!(
            stderr.matches("warning:").count(),
            1,
            "{key} {args:?}: {stderr}"
        );
        let warning = stderr.lines().find(|l| l.contains("warning:")).unwrap();
        assert!(
            warning.contains(".git-std.toml") && warning.contains(key),
            "{key} {args:?}: {warning}"
        );
        assert_eq!(text(&output.stdout), text(&expected.stdout), "{args:?}");
    }
}

#[test]
fn lint_warns() {
    assert_warns(&["lint", "feat: a"]);
    assert_warns(&["lint", "feat: a", "--format", "json"]);
    assert_warns(&["lint", "feat: a", "--format", "sarif"]);
}

#[test]
fn commit_warns() {
    assert_warns(&["commit", "--type", "feat", "--message", "a", "--dry-run"]);
}

#[test]
fn changelog_warns() {
    assert_warns(&["changelog"]);
}

#[test]
fn version_warns() {
    assert_warns(&["version", "--next"]);
    assert_warns(&["version", "--format", "json"]);
}

#[test]
fn registry_warns() {
    assert_warns(&["registry"]);
    assert_warns(&["registry", "--format", "text"]);
}

#[test]
fn context_warns() {
    assert_warns(&["--context"]);
    assert_warns(&["--context", "--format", "json"]);
}

#[test]
fn the_rest_of_the_file_still_applies() {
    let dir = repository_with("tag_prefx = \"rel-\"\n");
    // `strict` and `types` of the file refuse the type `docs`.
    let output = git_std(dir.path(), &["lint", "docs: a"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
}

#[test]
fn bump_stops() {
    for (known, unknown, key) in UNKNOWN {
        for args in [
            &["bump", "--dry-run"][..],
            &["bump", "--stable", "--dry-run"],
        ] {
            let dir = repository_with(&format!("{known}{unknown}"));
            let output = git_std(dir.path(), args);
            let stderr = text(&output.stderr);
            assert_eq!(output.status.code(), Some(2), "{key} {args:?}: {stderr}");
            assert_eq!(stderr.matches("error:").count(), 1, "{key}: {stderr}");
            assert!(
                stderr.contains(".git-std.toml") && stderr.contains(key),
                "{key} {args:?}: {stderr}"
            );
            assert_eq!(text(&output.stdout), "", "{key} {args:?}");
        }
    }
}

/// git-std 0.3.0 to 0.12.2 wrote `scheme` to `[versioning]` with
/// `bump --stable` and never used it, so its message says what to do.
#[test]
fn the_scheme_key_of_versioning_has_its_own_message() {
    let dir = repository_with("[versioning]\nscheme = \"patch\"\n");
    let has_advice = |text: &str| {
        text.contains(".git-std.toml")
            && text.contains("versioning.scheme")
            && text.contains("only at the top of the file and in [[packages]]")
            && text.contains("move scheme = \"patch\" to the top of the file")
    };
    for args in [
        &["bump", "--dry-run"][..],
        &["bump", "--stable", "--dry-run"],
    ] {
        let output = git_std(dir.path(), args);
        let stderr = text(&output.stderr);
        assert_eq!(output.status.code(), Some(2), "{args:?}: {stderr}");
        assert!(has_advice(&stderr), "{args:?}: {stderr}");
        assert!(!stderr.contains("unknown key"), "{args:?}: {stderr}");
    }

    let output = git_std(dir.path(), &["lint", "feat: a"]);
    let stderr = text(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    assert_eq!(stderr.matches("warning:").count(), 1, "{stderr}");
    assert!(has_advice(&stderr), "{stderr}");

    let output = git_std(dir.path(), &["doctor"]);
    let stderr = text(&output.stderr);
    let hint = stderr
        .lines()
        .find(|l| l.contains("hint:") && has_advice(l));
    assert!(hint.is_some(), "{stderr}");
}

#[test]
fn bump_reports_in_json() {
    let dir = repository_with("tag_prefx = \"rel-\"\n");
    let output = git_std(dir.path(), &["bump", "--dry-run", "--format", "json"]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let diagnostic = &json["diagnostics"][0];
    assert_eq!(diagnostic["code"], "GITSTD-IO-READ", "{json}");
    let message = diagnostic["message"].as_str().unwrap();
    assert!(
        message.contains(".git-std.toml") && message.contains("tag_prefx"),
        "{message}"
    );
    assert_eq!(text(&output.stderr), "");
}

#[test]
fn a_bump_changes_nothing() {
    for args in [&["bump", "--yes"][..], &["bump", "--stable", "--yes"]] {
        let dir = repository_with("tag_prefx = \"rel-\"\n");
        git(dir.path(), &["add", "-A"]);
        git(dir.path(), &["commit", "-qm", "chore: config"]);
        let head = git(dir.path(), &["rev-parse", "HEAD"]);
        let branches = git(dir.path(), &["branch", "--list"]);
        let output = git_std(dir.path(), args);
        assert_eq!(output.status.code(), Some(2), "{args:?}: {output:?}");
        assert_eq!(git(dir.path(), &["status", "--porcelain"]), "", "{args:?}");
        assert_eq!(git(dir.path(), &["rev-parse", "HEAD"]), head, "{args:?}");
        assert_eq!(git(dir.path(), &["tag"]), "v1.0.0\n", "{args:?}");
        assert_eq!(git(dir.path(), &["branch", "--list"]), branches, "{args:?}");
    }
}

#[test]
fn doctor_reports_the_key_and_shows_the_values_of_the_file() {
    let dir = repository_with("tag_prefx = \"rel-\"\n");
    let output = git_std(dir.path(), &["doctor"]);
    let stderr = text(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    let hint = stderr
        .lines()
        .find(|l| l.contains("hint:") && l.contains("tag_prefx"))
        .unwrap_or_else(|| panic!("no hint names the key: {stderr}"));
    // The text of the warning: the values of the file apply, so it is not "invalid".
    let warning = "hint: .git-std.toml: unknown key tag_prefx (";
    assert!(hint.contains(warning), "{hint}");
    assert!(!stderr.contains("warning:"), "{stderr}");

    let output = git_std(dir.path(), &["doctor", "--format", "json"]);
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["status"], "fail", "{json}");
    let hints = json["hints"].as_array().unwrap();
    assert!(
        hints
            .iter()
            .filter_map(|h| h.as_str())
            .any(|h| h.contains(".git-std.toml") && h.contains("tag_prefx")),
        "{json}"
    );
    let rows = json["sections"]["configuration"].as_array().unwrap();
    let strict = rows.iter().find(|r| r["key"] == "strict").unwrap();
    assert_eq!(strict["value"], "true", "{json}");
    assert_eq!(strict["source"], "file", "{json}");
    assert_eq!(text(&output.stderr), "");
}
