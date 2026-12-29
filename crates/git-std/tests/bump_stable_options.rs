use assert_cmd::Command;

#[test]
fn minor_precedes_monorepo_options() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(".git-std.toml"), "monorepo = true\n").unwrap();
    Command::cargo_bin("git-std")
        .unwrap()
        .current_dir(dir.path())
        .args(["bump", "--dry-run", "--minor", "--prerelease"])
        .assert()
        .code(2)
        .stdout("")
        .stderr("error: --minor needs --stable\n");
}
