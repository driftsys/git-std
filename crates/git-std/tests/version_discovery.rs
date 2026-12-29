//! A discovery failure leaves the current release fields available.
mod version_plan;

use version_plan::{PLAN, command, git, json, repository, stdout};

#[test]
fn invalid_workspace_preserves_describe_in_json() {
    let repo = repository("semver", false, None, "chore: init");
    let dir = repo.path();
    git(dir, &["tag", "v1.4.0"]);
    std::fs::write(dir.join(".git-std.toml"), "monorepo = true\n").unwrap();
    std::fs::write(dir.join("Cargo.toml"), "[workspace\nmembers = []").unwrap();
    let describe = stdout(dir, &["version", "--describe"]);
    let doc = json(dir, &["version", "--describe", "--format", "json"]);
    assert_eq!(doc["describe"], describe.trim());
    assert_eq!(doc["diagnostics"][0]["code"], "GITSTD-IO-READ");
    let message = "cannot read Cargo.toml: it is not a valid TOML file";
    assert_eq!(doc["diagnostics"][0]["message"], message);
    command(dir)
        .args(PLAN)
        .assert()
        .code(2)
        .stdout(predicates::str::contains(message));
}
