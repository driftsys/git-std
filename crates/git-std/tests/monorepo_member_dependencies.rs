//! Versions that `git std bump` writes into the dependencies of the members of
//! a Cargo workspace.

mod monorepo_support;

use monorepo_support::{BOTH, CARGO_A, CARGO_B, bump, cargo, git, repository, versions};

const B: &str = "crates/b/change";

/// The manifest of `a` with a dependency on `b` in `table`.
fn a_with(table: &str, requirement: &str) -> String {
    format!("{CARGO_A}\n[{table}]\nb = {{ path = \"../b\", version = \"{requirement}\" }}\n")
}

/// The entry for `b` in the release commit.
fn entry(repo: &std::path::Path) -> String {
    versions(repo, "crates/a/Cargo.toml").pop().unwrap()
}

/// Check that Cargo accepted the release commit, with `b` at `version`.
fn assert_released(repo: &std::path::Path, version: &str) {
    let locked = versions(repo, "Cargo.lock");
    assert!(
        locked.contains(&format!("version = \"{version}\"")),
        "{locked:?}"
    );
    assert_eq!(git(repo, &["status", "--porcelain"]), "");
}

#[test]
fn every_kind_of_dependency_gets_the_new_version() {
    for table in [
        "dependencies",
        "dev-dependencies",
        "build-dependencies",
        "target.'cfg(unix)'.dependencies",
    ] {
        let a = a_with(table, "2.0.0");
        let files = cargo(&[("crates/a/Cargo.toml", &a)]);
        let repo = repository(&files, "feat!: change", &BOTH);

        bump(repo.path(), &[]);

        let expected = "b = { path = \"../b\", version = \"3.0.0\" }";
        assert_eq!(entry(repo.path()), expected, "{table}");
        assert_released(repo.path(), "3.0.0");
    }
}

/// A development dependency does not give `a` a new version.
#[test]
fn a_member_that_is_not_released_changes_too() {
    let a = a_with("dev-dependencies", "2.0.0");
    let files = cargo(&[("crates/a/Cargo.toml", &a)]);
    for args in [&[][..], &["--package", "b"]] {
        let repo = repository(&files, "feat!: change", &[B]);

        let printed = bump(repo.path(), args);

        let line = printed.lines().find(|l| l.contains("crates/a/Cargo.toml"));
        assert!(
            line.unwrap().ends_with(" dependencies updated"),
            "{printed}"
        );
        let expected = [
            "version = \"1.0.0\"",
            "b = { path = \"../b\", version = \"3.0.0\" }",
        ];
        assert_eq!(versions(repo.path(), "crates/a/Cargo.toml"), expected);
        assert_released(repo.path(), "3.0.0");
    }
}

#[test]
fn a_leading_operator_stays() {
    for (operator, version) in [("=", "2.0.0"), ("=", " 2.0.0"), ("^", "2"), ("~", "2.0")] {
        let a = a_with("dependencies", &format!("{operator}{version}"));
        let files = cargo(&[("crates/a/Cargo.toml", &a)]);
        let repo = repository(&files, "feat!: change", &BOTH);

        bump(repo.path(), &[]);

        let expected = format!("b = {{ path = \"../b\", version = \"{operator}3.0.0\" }}");
        assert_eq!(entry(repo.path()), expected);
        assert_released(repo.path(), "3.0.0");
    }
}

#[test]
fn a_requirement_with_several_conditions_stays() {
    for (requirement, has_warning) in [
        (">=2, <4", false),
        (">=2, <3", true),
        ("^2.0.0-alpha, <3", true),
        ("2.*", true),
    ] {
        let a = a_with("dependencies", requirement);
        let files = cargo(&[("crates/a/Cargo.toml", &a)]);
        let repo = repository(&files, "feat!: change", &BOTH);

        let printed = bump(repo.path(), &[]);

        let expected = format!("b = {{ path = \"../b\", version = \"{requirement}\" }}");
        assert_eq!(entry(repo.path()), expected);
        let warning = format!(
            "crates/a/Cargo.toml: the requirement \"{requirement}\" for b does not match 3.0.0"
        );
        assert_eq!(printed.contains(&warning), has_warning, "{printed}");
    }
}

#[test]
fn a_bump_without_monorepo_mode_writes_the_new_version() {
    let a = a_with("dependencies", "3.0.0");
    let b = CARGO_B.replace("2.0.0", "3.0.0");
    let files = cargo(&[
        (".git-std.toml", ""),
        ("crates/a/Cargo.toml", &a),
        ("crates/b/Cargo.toml", &b),
    ]);
    let repo = repository(&files, "feat!: change", &BOTH);

    bump(repo.path(), &[]);

    let expected = "b = { path = \"../b\", version = \"4.0.0\" }";
    assert_eq!(entry(repo.path()), expected);
    assert_released(repo.path(), "4.0.0");
}

#[test]
fn an_entry_without_a_version_or_without_a_new_version_stays() {
    let entries = "\n[dependencies]\nb = { path = \"../b\" }\n";
    let a = format!("{CARGO_A}{entries}");
    let repo = repository(
        &cargo(&[("crates/a/Cargo.toml", &a)]),
        "feat!: change",
        &BOTH,
    );
    bump(repo.path(), &[]);
    let manifest = git(repo.path(), &["show", "HEAD:crates/a/Cargo.toml"]);
    assert!(manifest.ends_with(entries), "{manifest}");

    let a = a_with("dependencies", "2.0");
    let files = cargo(&[("crates/a/Cargo.toml", &a)]);
    let repo = repository(&files, "feat: add", &["crates/a/change"]);
    bump(repo.path(), &[]);
    assert_eq!(
        entry(repo.path()),
        "b = { path = \"../b\", version = \"2.0\" }"
    );
}

/// The plan of a dry run gives the exact content of each version file.
#[test]
fn the_plan_includes_the_changed_dependencies() {
    use sha2::{Digest, Sha256};

    let a = a_with("dependencies", "3.0.0");
    let b = CARGO_B.replace("2.0.0", "3.0.0");
    let tool = "[package]\nname = \"tool\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\
        publish = false\n\n[dependencies]\nb = { path = \"../b\", version = \"3.0.0\" }\n";
    let files = cargo(&[
        (".git-std.toml", ""),
        ("crates/a/Cargo.toml", &a),
        ("crates/b/Cargo.toml", &b),
        ("crates/tool/Cargo.toml", tool),
        ("crates/tool/src/lib.rs", ""),
    ]);
    let repo = repository(&files, "feat!: change", &BOTH);

    let output = monorepo_support::bump_output(repo.path(), &["--dry-run", "--format", "json"]);
    let plan: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let printed = bump(repo.path(), &[]);
    let line = printed
        .lines()
        .find(|l| l.contains("crates/tool/Cargo.toml"));
    assert!(
        line.unwrap().ends_with(" dependencies updated"),
        "{printed}"
    );

    let mut targets = Vec::new();
    for effect in plan["effects"].as_array().unwrap() {
        if effect["kind"] != "version_file" {
            continue;
        }
        let target = effect["target"].as_str().unwrap();
        let written = std::fs::read(repo.path().join(target)).unwrap();
        let digest: String = Sha256::digest(&written)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let planned = effect["after_sha256"].as_str().unwrap();
        assert!(planned.ends_with(&digest), "{target}: {effect}");
        targets.push(target.to_string());
    }
    for member in ["a", "b", "tool"] {
        let manifest = format!("crates/{member}/Cargo.toml");
        assert!(targets.contains(&manifest), "{manifest}: {targets:?}");
    }
}

/// Cargo makes such a crate a member without an entry in `members`.
#[test]
fn a_crate_that_only_a_path_names_changes_too() {
    let a = format!("{CARGO_A}\n[dev-dependencies]\ntool = {{ path = \"../../tool\" }}\n");
    let tool = "[package]\nname = \"tool\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
        [dependencies]\nb = { path = \"../crates/b\", version = \"2.0.0\" }\n";
    let files = cargo(&[
        ("crates/a/Cargo.toml", &a),
        ("tool/Cargo.toml", tool),
        ("tool/src/lib.rs", ""),
    ]);
    let repo = repository(&files, "feat!: change", &[B]);

    bump(repo.path(), &[]);

    let entry = versions(repo.path(), "tool/Cargo.toml").pop().unwrap();
    assert_eq!(entry, "b = { path = \"../crates/b\", version = \"3.0.0\" }");
    assert_released(repo.path(), "3.0.0");
}

#[test]
fn a_crate_outside_the_repository_stays() {
    let outside = tempfile::tempdir().unwrap();
    let manifest = outside.path().join("Cargo.toml");
    let a = format!(
        "{CARGO_A}\n[dev-dependencies]\nx = {{ path = \"{}\" }}\n",
        outside.path().display()
    );
    let repo = repository(
        &cargo(&[("crates/a/Cargo.toml", &a)]),
        "feat!: change",
        &[B],
    );
    let content = format!(
        "[package]\nname = \"x\"\nversion = \"1.0.0\"\n\n[dependencies]\n\
         b = {{ path = \"{}/crates/b\", version = \"2.0.0\" }}\n",
        repo.path().display()
    );
    std::fs::write(&manifest, &content).unwrap();

    bump(repo.path(), &[]);

    assert_eq!(std::fs::read_to_string(&manifest).unwrap(), content);
}

#[test]
fn packages_without_a_common_workspace_change_too() {
    let config = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"crates/a\"\n\
        [[packages]]\nname = \"b\"\npath = \"crates/b\"\n";
    let a = a_with("dev-dependencies", "2.0.0");
    let lock = "version = 4\n\n[[package]]\nname = \"a\"\nversion = \"1.0.0\"\n\
        dependencies = [\n \"b\",\n]\n\n[[package]]\nname = \"b\"\nversion = \"2.0.0\"\n";
    let files = [
        (".git-std.toml", config),
        ("crates/a/Cargo.toml", &a),
        ("crates/a/Cargo.lock", lock),
        ("crates/a/src/lib.rs", ""),
        ("crates/b/Cargo.toml", CARGO_B),
        ("crates/b/src/lib.rs", ""),
    ];
    let repo = repository(&files, "feat!: change", &[B]);

    bump(repo.path(), &[]);

    assert_eq!(
        entry(repo.path()),
        "b = { path = \"../b\", version = \"3.0.0\" }"
    );
    let locked = versions(repo.path(), "crates/a/Cargo.lock");
    assert_eq!(locked, ["version = \"1.0.0\"", "version = \"3.0.0\""]);
    assert_eq!(git(repo.path(), &["status", "--porcelain"]), "");
}

/// The member `a` names the crate `tool` only through the shared list.
#[test]
fn a_crate_that_only_the_shared_list_names_changes_too() {
    let root = "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"2\"\n\n\
        [workspace.dependencies]\ntool = { path = \"tool\" }\n";
    let a = format!("{CARGO_A}\n[dev-dependencies]\ntool = {{ workspace = true }}\n");
    let tool = "[package]\nname = \"tool\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
        [dependencies]\nb = { path = \"../crates/b\", version = \"2.0.0\" }\n";
    let files = cargo(&[
        ("Cargo.toml", root),
        ("crates/a/Cargo.toml", &a),
        ("tool/Cargo.toml", tool),
        ("tool/src/lib.rs", ""),
    ]);
    let repo = repository(&files, "feat!: change", &[B]);

    bump(repo.path(), &[]);

    let entry = versions(repo.path(), "tool/Cargo.toml").pop().unwrap();
    assert_eq!(entry, "b = { path = \"../crates/b\", version = \"3.0.0\" }");
    assert_released(repo.path(), "3.0.0");
}

#[cfg(unix)]
#[test]
fn a_manifest_that_links_outside_the_repository_stays() {
    let outside = tempfile::tempdir().unwrap();
    let manifest = outside.path().join("Cargo.toml");
    let repo = repository(&cargo(&[]), "chore: change", &["crates/a/change"]);
    let content = a_with("dev-dependencies", "2.0.0");
    std::fs::write(&manifest, &content).unwrap();
    std::fs::remove_file(repo.path().join("crates/a/Cargo.toml")).unwrap();
    std::os::unix::fs::symlink(&manifest, repo.path().join("crates/a/Cargo.toml")).unwrap();
    std::fs::write(repo.path().join(B), "new\n").unwrap();
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "--quiet", "-m", "feat!: change"]);

    bump(repo.path(), &["--package", "b"]);

    assert_eq!(std::fs::read_to_string(&manifest).unwrap(), content);
}
