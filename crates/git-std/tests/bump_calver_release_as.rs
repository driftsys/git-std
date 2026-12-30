//! `git std bump --release-as <version>` with calver.

mod version_file_support;

use version_file_support::{git, released, repository, std_command, succeeds, text};

const FILES: [(&str, &str); 3] = [
    (".git-std.toml", "scheme = \"calver\"\n"),
    ("VERSION", "1.0.0\n"),
    ("project.json", "{\"version\": \"1.0.0\"}\n"),
];

#[test]
fn white_space_around_the_version_is_removed() {
    for version in ["2026.12.5\r", " 2026.12.5\n", "\t2026.12.5\u{a0}"] {
        let repo = repository(&FILES);
        succeeds(repo.path(), &["bump", "--release-as", version]);
        assert_eq!(released(repo.path(), "VERSION"), "2026.12.5\n");
        let json = released(repo.path(), "project.json");
        assert_eq!(json, "{\"version\": \"2026.12.5\"}\n");
        assert_eq!(git(repo.path(), &["tag", "--points-at"]), "v2026.12.5\n");
    }
}

#[test]
fn a_version_with_other_characters_stops_the_bump() {
    let repo = repository(&FILES);
    let state = || git(repo.path(), &["for-each-ref"]) + &git(repo.path(), &["status", "--short"]);
    let before = state();
    for version in [
        "",
        " ",
        "2026.12 5",
        "2026\n12",
        "2026.\u{7f}5",
        "2026\"12",
        "2026\\12",
    ] {
        for options in [
            &[][..],
            &["--dry-run"],
            &["--no-tag"],
            &["--no-commit"],
            &["--force"],
            &["--dry-run", "--format", "json"],
            &["--format", "json"],
        ] {
            let args = [&["bump", "--release-as", version], options].concat();
            let output = std_command(repo.path(), &args);
            assert_eq!(output.status.code(), Some(2), "{args:?}: {output:?}");
            let printed = text(&output.stdout) + &text(&output.stderr);
            assert!(
                printed.contains("invalid --release-as version"),
                "{args:?}: {printed}"
            );
            assert_eq!(state(), before, "{args:?}");
        }
    }
}

#[test]
fn a_level_with_white_space_is_a_level() {
    let repo = repository(&FILES);
    let output = std_command(repo.path(), &["bump", "--release-as", "patch\n"]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let error = text(&output.stderr);
    assert!(
        error.contains("--release-as patch/minor/major is not supported"),
        "{error}"
    );
}

const YEARLY: &str = "scheme = \"calver\"\n[versioning]\ncalver_format = \"YYYY.PATCH\"\n";

/// The version that `--first-release` plans in a repository without a tag of this scheme.
fn first_of_the_year() -> String {
    let repo = repository(&[(".git-std.toml", YEARLY), ("VERSION", "1.0.0\n")]);
    git(repo.path(), &["tag", "-d", "v1.0.0"]);
    let output = succeeds(repo.path(), &["version", "--next"]);
    text(&output.stdout).trim().to_string()
}

#[test]
fn a_first_release_does_not_continue_from_the_last_tag() {
    loop {
        let first = first_of_the_year();
        let repo = repository(&[(".git-std.toml", YEARLY), ("VERSION", "1.0.0\n")]);
        git(repo.path(), &["tag", "-d", "v1.0.0"]);
        git(repo.path(), &["tag", &format!("v{first}"), "HEAD"]);
        git(
            repo.path(),
            &["commit", "--allow-empty", "-m", "fix: change"],
        );
        let output = std_command(repo.path(), &["bump", "--first-release", "--dry-run"]);
        // Try again if the year changed during the test.
        if first_of_the_year() != first {
            continue;
        }
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        let error = text(&output.stderr);
        assert!(
            error.contains(&format!("tag 'v{first}' already exists")),
            "{error}"
        );
        break;
    }
}

#[test]
fn release_as_has_priority_over_first_release() {
    let repo = repository(&FILES);
    succeeds(
        repo.path(),
        &["bump", "--first-release", "--release-as", "2001.2.3"],
    );
    assert_eq!(released(repo.path(), "VERSION"), "2001.2.3\n");
}
