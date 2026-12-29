//! Version queries before the first release.
mod version_plan;
use version_plan::{PLAN, command, json, repository, stdout};

type Case<'a> = (&'a str, Option<&'a str>, &'a str, &'a str, &'a str);

const CASES: [Case<'_>; 3] = [
    ("patch", Some("1.0.0"), "fix: one", "1.0.1", "patch"),
    ("semver", Some("1.0.0"), "feat: one", "1.1.0", "minor"),
    ("semver", None, "feat: one", "0.0.1", "patch"),
];

#[test]
fn next_is_the_version_of_the_plan_without_a_tag() {
    for (scheme, base, message, expected, _) in CASES {
        let repo = repository(scheme, false, base, message);
        let dir = repo.path();
        let plan = json(dir, PLAN);
        assert_eq!(plan["version"], expected);
        assert_eq!(stdout(dir, &["version", "--next"]), format!("{expected}\n"));
    }
}

#[test]
fn the_label_follows_the_plan_without_a_tag() {
    for (scheme, base, message, _, label) in CASES {
        let repo = repository(scheme, false, base, message);
        assert_eq!(
            stdout(repo.path(), &["version", "--label"]),
            format!("{label}\n")
        );
    }
}

#[test]
fn no_bump_worthy_commit_gives_the_base_version_and_none() {
    let repo = repository("semver", false, Some("1.0.0"), "chore: one");
    let dir = repo.path();
    assert_eq!(json(dir, PLAN)["status"], "skipped");
    assert_eq!(stdout(dir, &["version", "--next"]), "1.0.0\n");
    assert_eq!(stdout(dir, &["version", "--label"]), "none\n");
}

#[test]
fn a_chore_without_a_version_file_keeps_version_zero() {
    let repo = repository("semver", false, None, "chore: one");
    assert_eq!(stdout(repo.path(), &["version", "--next"]), "0.0.0\n");
    assert_eq!(stdout(repo.path(), &["version", "--label"]), "none\n");
}

#[test]
fn calver_gives_the_first_version_of_the_period() {
    let repo = repository("calver", false, None, "fix: one");
    let dir = repo.path();
    let plan = json(dir, PLAN);
    assert_eq!(
        stdout(dir, &["version", "--next"]).trim_end(),
        plan["version"]
    );
    assert_eq!(stdout(dir, &["version", "--label"]), "calver\n");
}

#[test]
fn a_monorepo_gives_the_root_version_of_the_plan() {
    for (scheme, base, message, expected, label) in [
        ("patch", None, "fix: one", Some("0.0.1"), "patch"),
        ("semver", Some("1.0.0"), "feat: one", Some("1.1.0"), "minor"),
        ("calver", None, "fix: one", None, "calver"),
    ] {
        let repo = repository(scheme, true, base, message);
        let dir = repo.path();
        let plan = json(dir, PLAN);
        if let Some(value) = expected {
            assert_eq!(plan["root_version"], value);
        }
        assert_eq!(
            stdout(dir, &["version", "--next"]).trim_end(),
            plan["root_version"]
        );
        assert_eq!(stdout(dir, &["version", "--label"]), format!("{label}\n"));
    }
}

#[test]
fn next_and_label_print_one_line_each() {
    let repo = repository("patch", false, Some("1.0.0"), "fix: one");
    assert_eq!(
        stdout(repo.path(), &["version", "--next", "--label"]),
        "1.0.1\npatch\n"
    );
}

#[test]
fn the_current_version_still_needs_a_tag() {
    let repo = repository("patch", false, Some("1.0.0"), "fix: one");
    for args in [
        &[][..],
        &["--describe"],
        &["--code"],
        &["--next", "--code"],
        &["--next", "--describe"],
        &["--label", "--describe"],
    ] {
        command(repo.path())
            .arg("version")
            .args(args)
            .assert()
            .code(1)
            .stdout("")
            .stderr("error: no version tag found for this branch\n");
    }
    let result = command(repo.path())
        .args(["version", "--next", "--format", "json"])
        .assert()
        .code(2);
    let document: serde_json::Value = serde_json::from_slice(&result.get_output().stdout).unwrap();
    assert_eq!(document["diagnostics"][0]["code"], "GITSTD-VERSION-NO-TAG");
    let calver = repository("calver", false, None, "fix: one");
    command(calver.path())
        .arg("version")
        .assert()
        .code(1)
        .stdout("")
        .stderr("error: no version tag found\n");
}

#[test]
fn json_without_a_commit_reports_a_missing_tag() {
    let repo = tempfile::tempdir().unwrap();
    version_plan::git(repo.path(), &["init", "--quiet", "--initial-branch=main"]);
    for args in [&[][..], &["--next"], &["--label"]] {
        let result = command(repo.path())
            .arg("version")
            .args(args)
            .args(["--format", "json"])
            .assert()
            .code(2);
        let document: serde_json::Value =
            serde_json::from_slice(&result.get_output().stdout).unwrap();
        assert_eq!(document["exit_code"], 2);
        assert_eq!(document["diagnostics"][0]["code"], "GITSTD-VERSION-NO-TAG");
    }
}

#[test]
fn text_without_a_commit_reports_a_missing_tag() {
    let repo = tempfile::tempdir().unwrap();
    version_plan::git(repo.path(), &["init", "--quiet", "--initial-branch=main"]);
    for (scheme, message) in [
        ("semver", "no version tag found for this branch"),
        ("calver", "no version tag found"),
    ] {
        std::fs::write(
            repo.path().join(".git-std.toml"),
            format!("scheme = \"{scheme}\"\n"),
        )
        .unwrap();
        for query in ["--next", "--label"] {
            command(repo.path())
                .args(["version", query])
                .assert()
                .code(1)
                .stdout("")
                .stderr(format!("error: {message}\n"));
        }
    }
}

#[test]
fn patch_ignores_the_feature_level_without_a_tag() {
    for monorepo in [false, true] {
        let repo = repository("patch", monorepo, Some("1.0.0"), "feat: one");
        assert_eq!(
            stdout(repo.path(), &["version", "--next", "--label"]),
            "1.0.1\npatch\n"
        );
    }
}

#[test]
fn semver_includes_commits_before_head() {
    let repo = repository("semver", false, Some("1.0.0"), "feat: one");
    version_plan::git(
        repo.path(),
        &["commit", "--allow-empty", "-m", "chore: two"],
    );
    assert_eq!(
        stdout(repo.path(), &["version", "--next", "--label"]),
        "1.1.0\nminor\n"
    );
}

#[test]
fn a_member_inheriting_the_workspace_version_keeps_the_root_version_separate() {
    let repo = repository("patch", true, None, "chore: init");
    let dir = repo.path();
    std::fs::write(
        dir.join("Cargo.toml"),
        r#"[package]
name = "root"
version = "1.0.0"

[workspace]
members = ["crates/core"]

[workspace.package]
version = "2.0.0"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("crates/core/Cargo.toml"),
        "[package]\nname = \"core\"\nversion.workspace = true\n",
    )
    .unwrap();
    version_plan::git(dir, &["add", "."]);
    version_plan::git(dir, &["commit", "-m", "fix: one"]);
    let plan = json(dir, PLAN);
    assert_eq!(plan["root_version"], "1.0.1");
    assert_eq!(
        stdout(dir, &["version", "--next"]).trim_end(),
        plan["root_version"]
    );
}

#[test]
fn calver_ignores_a_version_file_from_the_current_period() {
    let repo = repository("calver", false, None, "fix: one");
    let dir = repo.path();
    let first = json(dir, PLAN);
    std::fs::write(dir.join("VERSION"), first["version"].as_str().unwrap()).unwrap();
    version_plan::git(dir, &["add", "VERSION"]);
    version_plan::git(dir, &["commit", "-m", "fix: two"]);
    let plan = json(dir, PLAN);
    assert_eq!(
        stdout(dir, &["version", "--next"]).trim_end(),
        plan["version"]
    );
}
