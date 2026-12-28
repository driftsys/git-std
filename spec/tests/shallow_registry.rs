#[path = "../support/mod.rs"]
mod support;

#[test]
fn history_is_a_precondition() {
    let repo = support::TestRepo::new();
    let output = snapbox::cmd::Command::new(support::TestRepo::bin_path())
        .args(["registry", "--format", "json"])
        .current_dir(repo.path())
        .output()
        .unwrap();
    assert!(output.status.success());
    let registry: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(
        registry["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["code"] == "GITSTD-HISTORY-INCOMPLETE"
                && entry["class"] == "precondition")
    );
}
