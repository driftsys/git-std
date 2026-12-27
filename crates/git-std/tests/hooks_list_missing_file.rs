//! What `git std hook list` says about an active hook file whose `.hooks` file is not
//! there (#861).

mod hook_script_support;
mod init_support;

use hook_script_support::{healthy, shim, std_in, write_hook};
use init_support::write;

const MISSING: &str = "    .githooks/pre-commit.hooks is missing: the hook fails \u{2014} create the file; it can be empty";

/// The lines of `hook list` about `pre-commit`, with the exit code 0.
fn block(root: &std::path::Path) -> Vec<String> {
    let (code, _, output) = std_in(root, &["hook", "list"]);
    assert_eq!(code, 0, "{output}");
    let lines = output.lines().skip_while(|l| !l.contains("pre-commit ("));
    let block = lines.take_while(|l| !l.is_empty());
    block.map(str::to_owned).collect()
}

#[test]
fn an_active_shim_without_its_hooks_file_is_reported() {
    let repo = healthy();
    let root = repo.path();
    write_hook(root, "pre-commit", &shim("pre-commit"));

    let expected = ["  pre-commit (collect mode) [enabled]:", MISSING];
    assert_eq!(block(root), expected);
}

#[test]
fn an_empty_hooks_file_is_not_reported_as_missing() {
    let repo = healthy();
    let root = repo.path();
    write_hook(root, "pre-commit", &shim("pre-commit"));
    write(root, ".githooks/pre-commit.hooks", "");

    let expected = [
        "  pre-commit (collect mode) [enabled]:",
        "    (no commands)",
    ];
    assert_eq!(block(root), expected);
}

#[test]
fn a_hook_that_git_does_not_run_needs_no_hooks_file() {
    let repo = healthy();

    let expected = [
        "  pre-commit (collect mode) [disabled]:",
        "    (no commands)",
    ];
    assert_eq!(block(repo.path()), expected);
}

#[test]
fn the_json_output_does_not_show_the_missing_file() {
    let repo = healthy();
    let root = repo.path();
    write_hook(root, "pre-commit", &shim("pre-commit"));

    let (code, json, errors) = std_in(root, &["hook", "list", "--format", "json"]);
    assert_eq!((code, errors.as_str()), (0, ""));
    let hooks: serde_json::Value = serde_json::from_str(&json).unwrap();
    let hook = &hooks.as_array().unwrap()[0];
    let mut keys: Vec<_> = hook.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "commands",
            "enabled",
            "mode",
            "name",
            "schema_version",
            "tool_version"
        ],
        "{json}"
    );
    assert_eq!(hook["name"], "pre-commit");
    assert_eq!(hook["enabled"], true);
    assert_eq!(hook["commands"], serde_json::json!([]));
}

/// As `git std doctor`, give no 'create the file' remedy for a link without a target.
#[cfg(unix)]
#[test]
fn a_hooks_file_that_is_a_link_without_a_target_is_not_reported_as_missing() {
    let repo = healthy();
    let root = repo.path();
    write_hook(root, "pre-commit", &shim("pre-commit"));
    std::os::unix::fs::symlink("nowhere", root.join(".githooks/pre-commit.hooks")).unwrap();

    let expected = [
        "  pre-commit (collect mode) [enabled]:",
        "    (no commands)",
    ];
    assert_eq!(block(root), expected);
}

/// Git does not run a file without execute permission, so the hook does not fail.
#[cfg(unix)]
#[test]
fn a_shim_without_execute_permission_is_not_reported() {
    let repo = healthy();
    let root = repo.path();
    write_hook(root, "pre-commit", &shim("pre-commit"));
    hook_script_support::set_mode(&root.join(".githooks/pre-commit"), 0o644);

    let expected = [
        "  pre-commit (collect mode) [not executable]:",
        "    (no commands)",
    ];
    assert_eq!(block(root), expected);
}

#[test]
fn a_custom_script_with_a_call_and_without_its_hooks_file_is_reported() {
    let repo = healthy();
    let root = repo.path();
    let script = "#!/bin/sh\ngit std hook run pre-commit -- \"$@\"\n";
    write_hook(root, "pre-commit", script);

    let expected = ["  pre-commit (collect mode) [custom script]:", MISSING];
    assert_eq!(block(root), expected);
}
