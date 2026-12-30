#[path = "../support/mod.rs"]
mod support;

use snapbox::cmd::Command;
use support::TestRepo;

#[test]
fn bump_ignores_missing_deno_member() {
    let repo = TestRepo::new().with_config("monorepo=true\n");
    repo.git(&["branch", "-M", "main"]);
    repo.write(
        "deno.json",
        r#"{"workspace":["./packages/web","./apps/web"]}"#,
    );
    repo.write("packages/web/deno.json", r#"{"version":"1.4.2"}"#);
    repo.git(&["add", "."]);
    repo.git(&["commit", "-m", "feat: initial"]);
    repo.create_tag("web@1.4.2");
    std::fs::create_dir(repo.path().join("apps")).unwrap();
    repo.git(&["mv", "packages/web", "apps/web"]);
    repo.git(&["commit", "-m", "fix: move web"]);
    Command::new(TestRepo::bin_path())
        .args(["bump", "--dry-run"])
        .current_dir(repo.path())
        .assert()
        .code(0)
        .stderr_eq(snapbox::str![[r#"
...
[..]web: 1.4.2 → 1.4.3 [..]
...
"#]]);
}
