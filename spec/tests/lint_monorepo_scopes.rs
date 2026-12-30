#[path = "../support/mod.rs"]
mod support;

use snapbox::cmd::Command;
use support::TestRepo;

#[test]
fn lint_accepts_discovered_directory_scope() {
    let repo = TestRepo::new().with_config("monorepo=true\nstrict=true\n");
    repo.write("package.json", r#"{"workspaces":{"packages":["libs/*"]}}"#);
    repo.write("libs/web/package.json", r#"{"name":"@s/web"}"#);
    Command::new(TestRepo::bin_path())
        .args(["lint", "fix(web): change"])
        .current_dir(repo.path())
        .assert()
        .code(0);
}
