#[path = "../support/mod.rs"]
mod support;

use snapbox::cmd::Command;
use support::TestRepo;

#[test]
fn bump_continues_after_other_package_moves() {
    let repo = TestRepo::new().with_config("monorepo = true\n");
    repo.git(&["branch", "-M", "main"]);
    repo.write(
        "package.json",
        r#"{"workspaces":["packages/*","apps/*","libs/*"]}"#,
    );
    repo.write(
        "packages/web/package.json",
        r#"{"name":"@s/web","version":"1.4.2"}"#,
    );
    repo.write(
        "apps/web/package.json",
        r#"{"name":"@s/site","version":"1.4.2"}"#,
    );
    repo.git(&["add", "."]);
    repo.git(&["commit", "-m", "feat: initial"]);
    for tag in ["web@1.4.2", "@s/web@1.4.2", "@s/site@1.0.0"] {
        repo.create_tag(tag);
    }
    std::fs::create_dir(repo.path().join("libs")).unwrap();
    repo.git(&["mv", "packages/web", "libs/frontend"]);
    repo.git(&["commit", "-m", "refactor: move package"]);
    repo.write("apps/web/new", "change");
    repo.git(&["add", "."]);
    repo.git(&["commit", "-m", "fix: change"]);
    Command::new(TestRepo::bin_path())
        .args(["bump", "--dry-run"])
        .current_dir(repo.path())
        .assert()
        .code(0)
        .stderr_eq(snapbox::str![[r#"
...
[..]@s/site: 1.0.0 → 1.0.1 [..]
...
"#]]);
}
