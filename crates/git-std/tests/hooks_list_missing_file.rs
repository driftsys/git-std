//! What `git std hook list` says about an active hook file whose `.hooks` file is not
//! there (#861).

mod hook_script_support;
mod init_support;

use hook_script_support::{SCRIPT, healthy, outdated_shim, shim, std_in, write_hook};
use init_support::write;

/// An executable shim gets this line even if it also has Windows line ends.
const MISSING: &str = "    .githooks/pre-commit.hooks is missing: the hook fails \u{2014} create the file; it can be empty";

/// The lines of `hook list` about `pre-commit`, with the exit code 0.
fn block(root: &std::path::Path) -> Vec<String> {
    block_of(root, "pre-commit")
}

/// The lines of `hook list` about `hook`, with the exit code 0 and no error line.
fn block_of(root: &std::path::Path, hook: &str) -> Vec<String> {
    let (code, _, output) = std_in(root, &["hook", "list"]);
    assert_eq!(code, 0, "{output}");
    assert!(!output.contains("error:"), "{output}");
    let start = format!("  {hook} (");
    let lines = output.lines().skip_while(|l| !l.starts_with(&start));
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

/// The script can have a guard or ignore the exit code, so the line does not say that the
/// hook fails, and gives no remedy: an empty file can change what the script does.
#[test]
fn a_custom_script_with_a_call_and_without_its_hooks_file_is_reported() {
    let repo = healthy();
    let root = repo.path();
    let script = "#!/bin/sh\ngit std hook run commit-msg -- \"$@\"\n";
    write_hook(root, "commit-msg", script);

    let expected = [
        "  commit-msg (fail-fast mode) [custom script]:",
        "    .githooks/commit-msg.hooks is missing: 'git std hook run commit-msg' fails without it",
    ];
    assert_eq!(block_of(root, "commit-msg"), expected);
}

/// A link is not a shim that git-std wrote, also if its target has the text of one.
#[cfg(unix)]
#[test]
fn a_link_to_a_shim_gets_the_line_of_a_custom_script() {
    let repo = healthy();
    let root = repo.path();
    write_hook(root, "target", &shim("pre-commit"));
    std::os::unix::fs::symlink("target", root.join(".githooks/pre-commit")).unwrap();

    let expected = [
        "  pre-commit (collect mode) [custom script]:",
        "    .githooks/pre-commit.hooks is missing: 'git std hook run pre-commit' fails without it",
    ];
    assert_eq!(block(root), expected);
}

/// These files do not run the commands of the `.hooks` file, so its absence is not reported.
#[test]
fn a_hook_file_that_is_not_enabled_needs_no_hooks_file() {
    let states = [
        (SCRIPT.to_owned(), "custom script, no git-std call"),
        (outdated_shim("pre-commit"), "outdated shim"),
    ];
    for (text, label) in states {
        let repo = healthy();
        let root = repo.path();
        write_hook(root, "pre-commit", &text);

        let heading = format!("  pre-commit (collect mode) [{label}]:");
        assert_eq!(block(root), [heading.as_str(), "    (no commands)"]);
    }
}

/// A directory is not a missing file: the output stays as it was before #861.
#[test]
fn a_directory_with_the_name_of_the_hooks_file_is_not_reported_as_missing() {
    let repo = healthy();
    let root = repo.path();
    write_hook(root, "pre-commit", &shim("pre-commit"));
    std::fs::create_dir(root.join(".githooks/pre-commit.hooks")).unwrap();

    let (code, _, output) = std_in(root, &["hook", "list"]);
    assert_eq!(code, 0, "{output}");
    let lines: Vec<&str> = output.lines().take(3).collect();
    assert!(lines[0].starts_with("error: cannot read "), "{output}");
    assert_eq!(lines[1], "  pre-commit (collect mode) [enabled]:");
    assert_eq!(lines[2], "    (no commands)");
    assert!(!output.contains("is missing"), "{output}");
}

#[cfg(unix)]
#[test]
fn windows_line_ends_do_not_hide_a_missing_file() {
    for text in [
        shim("pre-commit").trim_end().to_owned() + "\r\n",
        shim("pre-commit").replace('\n', "\r\n"),
    ] {
        let repo = healthy();
        write_hook(repo.path(), "pre-commit", &text);
        assert_eq!(
            block(repo.path()),
            ["  pre-commit (collect mode) [Windows line ends]:", MISSING]
        );
    }
}

#[cfg(unix)]
#[test]
fn windows_line_ends_without_execute_permission_show_no_commands() {
    let repo = healthy();
    let root = repo.path();
    write_hook(
        root,
        "pre-commit",
        &shim("pre-commit").replace('\n', "\r\n"),
    );
    hook_script_support::set_mode(&root.join(".githooks/pre-commit"), 0o644);

    assert_eq!(
        block(root),
        [
            "  pre-commit (collect mode) [Windows line ends]:",
            "    (no commands)"
        ]
    );
}
