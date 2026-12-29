use assert_cmd::Command;

#[test]
fn minor_precedes_monorepo_options() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(".git-std.toml"), "monorepo = true\n").unwrap();
    for options in [
        &["--dry-run", "--minor", "--prerelease"][..],
        &["--minor", "--expect-plan", "abc"][..],
    ] {
        Command::cargo_bin("git-std")
            .unwrap()
            .current_dir(dir.path())
            .arg("bump")
            .args(options)
            .assert()
            .code(2)
            .stdout("")
            .stderr("error: --minor needs --stable\n");
    }
}
