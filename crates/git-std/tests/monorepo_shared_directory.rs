mod version_file_support;
use version_file_support::*;

const CONFIG: &str =
    "monorepo=true\n[[packages]]\nname='one'\npath='lib'\n[[packages]]\nname='two'\npath='./lib/'";
const MANIFEST: &str = r#"{"version":"1.0.0"}"#;

fn pair(second: &str, file: &str, content: &str) -> tempfile::TempDir {
    let repo = repository(&[(".git-std.toml", CONFIG), (file, content)]);
    let dir = repo.path();
    git(dir, &["tag", "one@1.0.0", "HEAD~"]);
    git(dir, &["tag", &format!("two@{second}"), "HEAD~"]);
    std::fs::write(dir.join("lib/change"), "new").unwrap();
    git(dir, &["add", "."]);
    git(dir, &["commit", "-m", "feat: change lib"]);
    repo
}

fn message(file: &str, second: &str) -> String {
    format!(
        "the packages 'one' and 'two' have the same directory and would write different versions in {file}: 1.1.0 and {second} (give each package its own directory)"
    )
}

fn stops(dir: &std::path::Path, expected: &str) {
    let refs = git(dir, &["for-each-ref"]);
    for args in [
        &["bump"][..],
        &["bump", "--dry-run"],
        &["bump", "--no-tag"],
        &["bump", "--no-commit"],
        &["bump", "--format", "json"],
    ] {
        let output = std_command(dir, args);
        assert_eq!(output.status.code(), Some(2), "{args:?}: {output:?}");
        if args.contains(&"json") {
            assert!(output.stderr.is_empty());
            let doc: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
            assert_eq!(doc["exit_code"], 2);
            assert_eq!(doc["diagnostics"].as_array().unwrap().len(), 1);
            assert_eq!(doc["diagnostics"][0]["code"], "GITSTD-BUMP-PLAN");
            assert_eq!(
                with_slashes(doc["diagnostics"][0]["message"].as_str().unwrap()),
                expected
            );
        } else {
            assert_eq!(
                with_slashes(&text(&output.stderr)),
                format!("error: {expected}\n")
            );
        }
        assert_eq!(git(dir, &["for-each-ref"]), refs);
        assert_eq!(git(dir, &["status", "--porcelain"]), "");
    }
}

#[test]
fn different_versions_stop() {
    let repo = pair("2.0.0", "lib/package.json", MANIFEST);
    stops(repo.path(), &message("lib/package.json", "2.1.0"));
}

#[test]
fn equal_versions_release() {
    let repo = pair("1.0.0", "lib/package.json", MANIFEST);
    succeeds(repo.path(), &["bump"]);
    assert!(released(repo.path(), "lib/package.json").contains("1.1.0"));
    succeeds(repo.path(), &["tag", "HEAD", "--dry-run"]);
}

#[test]
fn selected_package_releases() {
    let repo = pair("2.0.0", "lib/package.json", MANIFEST);
    succeeds(repo.path(), &["bump", "--package", "one"]);
    assert!(released(repo.path(), "lib/package.json").contains("1.1.0"));
    succeeds(repo.path(), &["tag", "HEAD", "--dry-run"]);
}

#[test]
fn cascade_package_stops() {
    let repo = pair(
        "2.0.0",
        "lib/package.json",
        r#"{"version":"1.0.0","dependencies":{"one":"1.0.0"}}"#,
    );
    git(repo.path(), &["tag", "-f", "two@2.0.0"]);
    stops(repo.path(), &message("lib/package.json", "2.0.1"));
}

#[test]
fn cargo_file_stops() {
    let repo = pair(
        "2.0.0",
        "lib/Cargo.toml",
        "[package]\nname='one'\nversion='1.0.0'\n",
    );
    stops(repo.path(), &message("lib/Cargo.toml", "2.1.0"));
}

#[test]
fn the_first_and_the_last_package_of_three_stop() {
    let config = format!("{CONFIG}\n[[packages]]\nname='three'\npath='lib'");
    let repo = repository(&[(".git-std.toml", &config), ("lib/package.json", MANIFEST)]);
    let dir = repo.path();
    for tag in ["one@1.0.0", "two@1.0.0", "three@2.0.0"] {
        git(dir, &["tag", tag, "HEAD~"]);
    }
    std::fs::write(dir.join("lib/change"), "new").unwrap();
    git(dir, &["add", "."]);
    git(dir, &["commit", "-m", "feat: change lib"]);
    let message = message("lib/package.json", "2.1.0").replace("'two'", "'three'");
    stops(dir, &message);
}
