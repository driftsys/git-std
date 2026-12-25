//! Verify that every CLI flag appears in the docs, and that the hook help
//! and USAGE.md state the arguments that hook commands receive.
//!
//! Runs `git-std <subcommand> --help` for each subcommand and checks
//! that every long flag (e.g. `--dry-run`) is mentioned in the docs.
//! This catches documentation drift when new flags are added to the
//! CLI but not reflected in the documentation.

use assert_cmd::Command;

/// Flags that are ubiquitous or intentionally undocumented.
const SKIP_FLAGS: &[&str] = &["--help", "--version", "--color"];

/// Subcommands whose flags should all appear in the docs.
const SUBCOMMANDS: &[&str] = &["commit", "lint", "bump", "tag", "changelog"];

fn git_std() -> Command {
    Command::cargo_bin("git-std").expect("binary git-std not found")
}

/// Extract long flags (e.g. `--dry-run`) from help output.
fn extract_flags(help: &str) -> Vec<String> {
    let mut flags = Vec::new();
    for line in help.lines() {
        let trimmed = line.trim();
        // clap help lines with flags look like:
        //   --flag-name <VALUE>
        //   -s, --flag-name
        for word in trimmed.split_whitespace() {
            if word.starts_with("--") {
                let clean = word.trim_end_matches(|c: char| !c.is_alphanumeric() && c != '-');
                if !clean.is_empty() {
                    flags.push(clean.to_string());
                }
                break;
            }
        }
    }
    flags
}

#[test]
fn usage_md_documents_all_flags() {
    let docs = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../docs/USAGE.md"))
        .expect("failed to read docs/USAGE.md");

    let mut missing: Vec<(String, String)> = Vec::new();

    for subcmd in SUBCOMMANDS {
        let output = git_std()
            .args([subcmd, "--help"])
            .output()
            .unwrap_or_else(|e| panic!("failed to run git-std {subcmd} --help: {e}"));

        let help = String::from_utf8_lossy(&output.stdout);
        let flags = extract_flags(&help);

        for flag in &flags {
            if SKIP_FLAGS.contains(&flag.as_str()) {
                continue;
            }
            let pattern = format!("`{flag}");
            if !docs.contains(&pattern) {
                missing.push((subcmd.to_string(), flag.clone()));
            }
        }
    }

    // Also check that all subcommands from top-level help are mentioned.
    let output = git_std()
        .arg("--help")
        .output()
        .expect("failed to run git-std --help");
    let help = String::from_utf8_lossy(&output.stdout);
    let mut missing_cmds: Vec<String> = Vec::new();
    let mut in_commands = false;
    for line in help.lines() {
        if line.starts_with("Commands:") {
            in_commands = true;
            continue;
        }
        if in_commands {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                break;
            }
            if let Some(cmd) = trimmed.split_whitespace().next()
                && cmd != "help"
                && !docs.contains(&format!("git std {cmd}"))
            {
                missing_cmds.push(cmd.to_string());
            }
        }
    }

    let mut errors = String::new();
    if !missing.is_empty() {
        errors.push_str("Flags missing from docs:\n");
        for (cmd, flag) in &missing {
            errors.push_str(&format!("  git std {cmd} {flag}\n"));
        }
    }
    if !missing_cmds.is_empty() {
        errors.push_str("Subcommands missing from docs:\n");
        for cmd in &missing_cmds {
            errors.push_str(&format!("  git std {cmd}\n"));
        }
    }

    assert!(errors.is_empty(), "\n{errors}");
}

#[test]
fn integration_contract_docs_cover_public_surfaces_and_verification_levels() {
    let docs_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs");
    let cli =
        std::fs::read_to_string(docs_root.join("CLI-CONTRACTS.md")).expect("CLI contract guide");
    for required in [
        "git std version --format json",
        "git std bump --dry-run --format json",
        "--expect-plan",
        "git std lint --format sarif",
        "git std hook list --format json",
        "git std hook run",
        "git std doctor --format json",
        "git std registry --format json",
        "schemas/v1/cli",
        "exit 0",
        "exit 1",
        "exit 2",
    ] {
        assert!(cli.contains(required), "CLI contract docs omit {required}");
    }

    let release = std::fs::read_to_string(docs_root.join("RELEASE-INTEGRITY.md"))
        .expect("release integrity guide");
    for required in [
        "x86_64-unknown-linux-musl",
        "aarch64-unknown-linux-musl",
        "x86_64-apple-darwin",
        "aarch64-apple-darwin",
        "x86_64-pc-windows-msvc",
        ".tar.gz.sha256",
        ".tar.gz.sigstore.json",
        ".tar.gz.spdx.json",
        ".tar.gz.provenance.sigstore.json",
        "Local verification",
        "Hosted verification",
        "Real-release verification",
    ] {
        assert!(
            release.contains(required),
            "release integrity docs omit {required}"
        );
    }
}

/// Join the words of a text with single spaces, so that a sentence matches
/// however its lines are wrapped.
fn unwrapped(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn hook_help_states_the_argument_contract() {
    let output = git_std()
        .args(["hook", "--help"])
        .output()
        .expect("failed to run git-std hook --help");
    let help = unwrapped(&String::from_utf8_lossy(&output.stdout));

    for required in [
        "commit-msg validates the commit message ($1 = message file)",
        "post-version runs after version files are updated ($1 = new version)",
        "A glob pattern at the end of a line decides whether the command runs. \
         If no file matches, the command is skipped without a message. \
         Pre-commit commands receive all staged files except deletions in $@, including files \
         that do not match the glob. \
         Other hooks receive Git's original arguments; for pre-push, $1 is the remote name, $2 \
         is the remote URL, and ref updates are provided on stdin:",
    ] {
        assert!(
            help.contains(required),
            "hook help omits {required:?}:\n{help}"
        );
    }
}

#[test]
fn usage_md_states_the_pre_push_argument_contract() {
    let docs = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../docs/USAGE.md"))
        .expect("failed to read docs/USAGE.md");
    let docs = unwrapped(&docs);

    for required in [
        "For `pre-push`, commands skip pushes that contain only ref deletions. Add `[delete]` after \
         the optional failure prefix when a command must also run for those pushes:",
        "Normal and mixed pushes run every command. Each executed command receives the remote \
         name as `$1`, the remote URL as `$2`, and both values through `$@`.",
        "Each command also receives an independent copy of the complete pre-push ref update \
         list on standard input.",
    ] {
        assert!(docs.contains(required), "docs/USAGE.md omits {required:?}");
    }
}
