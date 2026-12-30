#[path = "../support/mod.rs"]
mod support;

use snapbox::cmd::Command;
use support::TestRepo;

fn ignores_case() -> bool {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a"), "").unwrap();
    dir.path().join("A").exists()
}

#[cfg(unix)]
#[test]
fn hard_link_with_other_case_stops_bump() {
    if ignores_case() {
        return;
    }
    let repo =
        TestRepo::new().with_config("[[version_files]]\npath = 'App.txt'\nregex = 'app (.+)'\n");
    repo.write("app.txt", "app 1.0.0\n");
    repo.git(&["add", "."]);
    repo.git(&["commit", "-m", "feat: initial"]);
    repo.create_tag("v1.0.0");
    repo.write(".git/info/exclude", "/App.txt\n");
    std::fs::hard_link(repo.path().join("app.txt"), repo.path().join("App.txt")).unwrap();
    repo.write("change", "changed");
    repo.git(&["add", "change"]);
    repo.git(&["commit", "-m", "fix: change"]);
    Command::new(TestRepo::bin_path())
        .args(["bump"])
        .current_dir(repo.path())
        .assert()
        .code(2)
        .stderr_eq(snapbox::str![[r#"
...
error: cannot update App.txt: Git tracks the file as app.txt
...
"#]]);
    assert_eq!(
        std::fs::read_to_string(repo.path().join("app.txt")).unwrap(),
        "app 1.0.0\n"
    );
}

#[test]
fn wrong_case_package_stops_dry_run() {
    if !ignores_case() {
        return;
    }
    let repo =
        TestRepo::new().with_config("monorepo = true\n[[packages]]\nname = 'a'\npath = 'Pkg'\n");
    repo.write("pkg/VERSION", "1.0.0\n");
    repo.write("pkg/app.txt", "old");
    repo.git(&["add", "."]);
    repo.git(&["commit", "-m", "feat: initial"]);
    repo.create_tag("v1.0.0");
    repo.create_tag("a@1.0.0");
    repo.write("pkg/app.txt", "new");
    repo.git(&["commit", "-am", "fix: change app"]);
    Command::new(TestRepo::bin_path())
        .args(["bump", "--dry-run"])
        .current_dir(repo.path())
        .assert()
        .code(2)
        .stderr_eq(snapbox::str![[r#"
error: the package 'a' has the path 'Pkg', but Git tracks the directory as 'pkg' (write the path as Git tracks it in the workspace list or in [[packages]], or rename the directory)

"#]]);
}
