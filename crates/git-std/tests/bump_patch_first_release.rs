mod version_file_support;

use std::path::Path;

fn repository() -> tempfile::TempDir {
    version_file_support::repository(&[
        (".git-std.toml", "scheme = 'patch'"),
        ("VERSION", "1.0.0\n"),
    ])
}

fn bump(dir: &Path, args: &[&str]) -> assert_cmd::assert::Assert {
    assert_cmd::Command::cargo_bin("git-std")
        .unwrap()
        .current_dir(dir)
        .envs(version_file_support::NO_USER_CONFIG)
        .arg("bump")
        .args(args)
        .assert()
}

#[test]
fn first_release_reports_the_existing_patch_tag_as_json() {
    let repo = repository();
    let result = bump(
        repo.path(),
        &["--first-release", "--dry-run", "--format", "json"],
    )
    .code(2)
    .stderr("");
    let error: serde_json::Value = serde_json::from_slice(&result.get_output().stdout).unwrap();
    assert_eq!(error["status"], "error");
    assert_eq!(error["exit_code"], 2);
    assert_eq!(
        error["diagnostics"],
        serde_json::json!([{
            "code": "GITSTD-BUMP-PLAN",
            "severity": "error",
            "message": "tag 'v1.0.0' already exists, so this version is already released (to continue after it, commit this version in the version files first)",
        }])
    );
}
