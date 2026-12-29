pub mod shallow_support;
use serde_json::{Value, json};
use shallow_support::*;
use tempfile::TempDir;

fn version(repo: &TempDir, args: &[&str]) -> assert_cmd::assert::Assert {
    assert_cmd::Command::new(assert_cmd::cargo::cargo_bin!("git-std"))
        .current_dir(repo.path())
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_STD_NO_UPDATE_CHECK", "1")
        .env("NO_COLOR", "1")
        .arg("version")
        .args(args)
        .assert()
}

fn cut(source: &TempDir, tag: &str) -> TempDir {
    let repo = clone(source, &["--depth", "1"]);
    fetch_tag_alone(&repo, tag);
    repo
}

#[test]
fn next_label_and_describe_need_a_complete_range() {
    for (scheme, tag) in [
        ("semver", "v1.4.0"),
        ("patch", "v1.4.0"),
        ("calver", "v2026.12.3"),
    ] {
        let repo = cut(&origin(scheme), tag);
        let expected = format!(
            "error: the history since {tag} is not complete\n  \
             hint: this clone is shallow, so tags and commits can be missing: \
             fetch them with git fetch --unshallow --tags\n"
        );
        for query in ["--next", "--label", "--describe"] {
            for args in [vec![query], vec![query, "--code"]] {
                version(&repo, &args)
                    .code(1)
                    .stdout("")
                    .stderr(expected.clone());
            }
        }
    }
}

fn answer(repo: &TempDir, args: &[&str]) -> String {
    let output = version(repo, args).success().stderr("");
    String::from_utf8(output.get_output().stdout.clone()).unwrap()
}

#[test]
fn the_current_version_does_not_need_the_range() {
    let source = origin("semver");
    let repo = cut(&source, "v1.4.0");
    assert_eq!(answer(&repo, &[]), "1.4.0\n");
    assert_eq!(answer(&repo, &["--code"]), answer(&source, &["--code"]));
}

#[test]
fn json_has_null_fields_and_a_warning() {
    let schema: Value =
        serde_json::from_str(include_str!("../../../schemas/v1/cli/version.schema.json")).unwrap();
    let validator = jsonschema::draft202012::options().build(&schema).unwrap();
    for (scheme, current) in [
        ("semver", "1.4.0"),
        ("patch", "1.4.0"),
        ("calver", "2026.12.3"),
    ] {
        let source = origin(scheme);
        let tag = format!("v{current}");
        let repo = cut(&source, &tag);
        let code: u64 = answer(&source, &["--code"]).trim().parse().unwrap();
        for args in [
            &["--format", "json"][..],
            &["--format", "json", "--describe"],
        ] {
            let doc: Value = serde_json::from_str(&answer(&repo, args)).unwrap();
            validator.validate(&doc).unwrap();
            assert_eq!(doc["status"], "success");
            assert_eq!(doc["version"], current);
            assert_eq!(doc["code"], code);
            for field in ["next", "label", "describe"] {
                assert_eq!(doc.get(field), Some(&Value::Null), "{field}");
            }
            assert_eq!(
                doc["diagnostics"],
                json!([{
                    "code": "GITSTD-HISTORY-INCOMPLETE",
                    "severity": "warning",
                    "message": format!("the history since {tag} is not complete")
                }])
            );
        }
    }
}

#[test]
fn a_complete_range_answers_as_the_full_repository() {
    let source = origin("semver");
    let release = tagged("semver");
    for (full, depth) in [(&source, "4"), (&source, "3"), (&release, "1")] {
        let repo = clone(full, &["--depth", depth]);
        for args in [
            &["--next"][..],
            &["--label"],
            &["--describe"],
            &["--format", "json"],
            &["--describe", "--format", "json"],
        ] {
            assert_eq!(answer(&repo, args), answer(full, args));
        }
    }
}

#[test]
fn an_unrelated_boundary_does_not_stop_a_tagless_query() {
    let source = origin("semver");
    let repo = clone(&source, &["--no-tags"]);
    let expected = answer(&repo, &["--next", "--label"]);
    commit(source.path(), "other", "fix: unrelated");
    git(repo.path(), &["fetch", "--depth", "1", "origin", "main"]);
    assert_eq!(
        git(repo.path(), &["rev-parse", "--is-shallow-repository"]),
        "true"
    );
    assert_eq!(answer(&repo, &["--next", "--label"]), expected);
}

#[test]
fn incomplete_history_uses_the_configured_prefix() {
    let source = origin("semver");
    git(
        source.path(),
        &["tag", "-a", "rel-1.4.0", "HEAD~2", "-m", "release"],
    );
    let repo = cut(&source, "rel-1.4.0");
    std::fs::write(
        repo.path().join(".git-std.toml"),
        "[versioning]\ntag_prefix = \"rel-\"\n",
    )
    .unwrap();
    let message = "the history since rel-1.4.0 is not complete";
    version(&repo, &["--next"])
        .code(1)
        .stdout("")
        .stderr(predicates::str::starts_with(format!("error: {message}\n")));
    let doc: Value = serde_json::from_str(&answer(&repo, &["--next", "--format", "json"])).unwrap();
    assert_eq!(doc["diagnostics"][0]["message"], message);
}

#[test]
fn monorepo_next_checks_only_the_root_range() {
    let source = tagged_monorepo();
    let repo = cut(&source, "v1.4.0");
    fetch_tag_alone(&repo, "core@1.0.0");
    version(&repo, &["--next"])
        .code(1)
        .stdout("")
        .stderr(predicates::str::starts_with(
            "error: the history since v1.4.0 is not complete\n",
        ));
    let complete = clone(&source, &["--depth", "3"]);
    assert_eq!(answer(&complete, &["--next"]), answer(&source, &["--next"]));
}
