#[path = "../support/mod.rs"]
mod support;

use support::TestRepo;

fn fixture(pattern: &str, content: &str) -> TestRepo {
    let mut repo = TestRepo::new().with_config(&format!(
        "[[version_files]]\npath = 'meta.txt'\nregex = '{pattern}'\n"
    ));
    repo.write("meta.txt", content);
    repo.git(&["add", "."]);
    repo.git(&["commit", "-m", "chore: initialize"]);
    repo.create_tag("v1.0.0");
    repo.add_commit("feat: add");
    repo
}

#[test]
fn damaging_pattern_stops_before_changes() {
    for args in [&["bump"][..], &["bump", "--dry-run"]] {
        let repo = fixture("version: (.*?)", "version: 1.0.0");
        let before = repo.snapshot_state();
        let refs = repo.git(&["show-ref"]);
        let index = repo.git(&["ls-files", "--stage"]);
        let output = std::process::Command::new(TestRepo::bin_path())
            .current_dir(repo.path())
            .args(args)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        assert!(String::from_utf8_lossy(&output.stderr).contains(
            "cannot update meta.txt: the first capture group of the regex does not capture the whole version"
        ));
        assert_eq!(repo.snapshot_state(), before);
        assert_eq!(repo.git(&["show-ref"]), refs);
        assert_eq!(repo.git(&["ls-files", "--stage"]), index);
        assert_eq!(repo.git(&["status", "--porcelain"]), "");
        assert_eq!(repo.read("meta.txt"), "version: 1.0.0");
    }
}

#[test]
fn empty_capture_is_filled() {
    let repo = fixture("version = \"(.*)\"", "version = \"\"");
    let output = std::process::Command::new(TestRepo::bin_path())
        .current_dir(repo.path())
        .arg("bump")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(repo.read("meta.txt"), "version = \"1.1.0\"");
}
