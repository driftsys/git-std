#[path = "../support/mod.rs"]
mod support;

use std::process::Command;
use support::TestRepo;

#[test]
fn bump_updates_ignored_manifest_without_staging_it() {
    let mut repo = TestRepo::new().with_package_json("1.0.0");
    repo.write("VERSION", "1.0.0\n");
    repo.write(".gitignore", "package.json\n");
    repo.git(&["add", "."]);
    repo.git(&["commit", "-m", "chore: init"]);
    repo.create_tag("v1.0.0");
    repo.add_commit("fix: change");
    let output = Command::new(TestRepo::bin_path())
        .current_dir(repo.path())
        .arg("bump")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(repo.git(&["tag", "--points-at", "HEAD"]), "v1.0.1");
    assert_eq!(
        repo.git(&["show", "--format=", "--name-only", "HEAD"]),
        "CHANGELOG.md\nVERSION"
    );
    assert!(repo.read("package.json").contains("1.0.1"));
    assert_eq!(repo.git(&["status", "--porcelain"]), "");
}
