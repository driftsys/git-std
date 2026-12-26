use serde::Serialize;

use super::LIFECYCLE_HOOKS;
use crate::contract::ContractMetadata;
use crate::ui;

pub(super) fn print_failure_hints(hook: &str) {
    if let Some(command) = skip_command(hook) {
        ui::hint(&format!("to skip this hook:    {command}"));
    }
    ui::hint("to skip all hooks:    GIT_STD_SKIP_HOOKS=1 git ...");
    ui::hint(&format!(
        "to disable a command: comment it out in .githooks/{hook}.hooks"
    ));
}

/// The command that runs the Git or git-std operation of `hook` without the
/// hook, or `None` for a hook that git-std does not know.
///
/// For `pre-push`, only the option is named: a `git push --no-verify` without
/// the refs of the failed push can push a release commit without its tag.
fn skip_command(hook: &str) -> Option<&'static str> {
    match hook {
        "pre-commit" | "commit-msg" => Some("git commit --no-verify"),
        "pre-push" => Some("add --no-verify to the git push command"),
        "prepare-commit-msg" | "post-commit" => Some("GIT_STD_SKIP_HOOKS=1 git commit"),
        "post-merge" => Some("GIT_STD_SKIP_HOOKS=1 git merge"),
        "bootstrap" => Some("GIT_STD_SKIP_HOOKS=1 git std bootstrap"),
        _ if LIFECYCLE_HOOKS.contains(&hook) => Some("GIT_STD_SKIP_HOOKS=1 git std bump"),
        _ => None,
    }
}

pub(super) fn format_display(command_text: &str, glob: Option<&str>) -> String {
    match glob {
        Some(glob) => format!("{command_text} ({glob})"),
        None => command_text.to_string(),
    }
}

#[derive(Clone, Serialize)]
pub(super) struct CommandExecutionJson {
    pub(super) command: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) glob: Option<String>,
    pub(super) exit_code: Option<i32>,
    pub(super) success: bool,
    pub(super) advisory: bool,
    pub(super) skipped: bool,
}

#[derive(Serialize)]
struct HooksRunResultJson {
    #[serde(flatten)]
    metadata: ContractMetadata,
    status: &'static str,
    hook: String,
    commands: Vec<CommandExecutionJson>,
    passed: usize,
    failed: usize,
    advisory_warnings: usize,
    skipped: usize,
    /// The fix-mode backup commit, when the hook saved one because the stash
    /// held the only copy of a file that a command changed (#624).
    #[serde(skip_serializing_if = "Option::is_none")]
    backup: Option<String>,
}

pub(super) fn emit_json_result(
    hook: &str,
    commands: &[CommandExecutionJson],
    has_failure: bool,
    backup: Option<&str>,
) -> i32 {
    let passed = commands
        .iter()
        .filter(|result| result.success && !result.skipped)
        .count();
    let failed = commands
        .iter()
        .filter(|result| !result.success && !result.advisory && !result.skipped)
        .count();
    let advisory_warnings = commands
        .iter()
        .filter(|result| !result.success && result.advisory && !result.skipped)
        .count();
    let skipped = commands.iter().filter(|result| result.skipped).count();

    let result = HooksRunResultJson {
        metadata: ContractMetadata::current(),
        status: if has_failure { "finding" } else { "success" },
        hook: hook.to_string(),
        commands: commands.to_vec(),
        passed,
        failed,
        advisory_warnings,
        skipped,
        backup: backup.map(str::to_string),
    };
    println!("{}", serde_json::to_string(&result).unwrap());
    if has_failure { 1 } else { 0 }
}
