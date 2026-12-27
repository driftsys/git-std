//! The hints about hook files that cannot run the commands of their `.hooks` file.

use std::path::Path;

use standard_githooks::KNOWN_HOOKS;

use crate::cli::hook::{HookScript, ScriptKind};

pub(super) fn hints(hooks_dir: &Path) -> Vec<String> {
    let mut hints = Vec::new();
    for hook in KNOWN_HOOKS {
        let path = hooks_dir.join(hook);
        let active = HookScript::read(&path, hook);
        // Another hint reports a file that cannot be read.
        let content = std::fs::read_to_string(hooks_dir.join(format!("{hook}.hooks")));
        let has_commands =
            content.is_ok_and(|content| !standard_githooks::parse(&content).is_empty());
        // The repair of an outdated shim includes the permission.
        if active.lacks_permission && active.kind != ScriptKind::OutdatedShim {
            hints.push(format!(
                ".githooks/{hook} is not executable, so Git does not run it"
            ));
        }
        if active.has_windows_line_ends {
            let repair = if active.is_custom() {
                String::new()
            } else {
                format!(" \u{2014} run 'git std hook enable {hook}'")
            };
            hints.push(format!(
                ".githooks/{hook} has Windows line ends, so the hook can fail{repair}"
            ));
            continue;
        }
        match active.kind {
            ScriptKind::Missing => {
                let off = HookScript::read(&hooks_dir.join(format!("{hook}.off")), hook);
                if has_commands && off.kind == ScriptKind::Missing {
                    hints.push(format!(
                        "{hook}.hooks has commands, but Git does not run them \
                         \u{2014} run 'git std init'"
                    ));
                }
            }
            ScriptKind::OutdatedShim => hints.push(format!(
                ".githooks/{hook} is an outdated git-std shim, which cannot run the commands \
                 \u{2014} run 'git std hook enable {hook}'"
            )),
            ScriptKind::Custom {
                calls_runner: false,
            } if has_commands => hints.push(missing_call(&path, hook)),
            ScriptKind::Shim | ScriptKind::Custom { .. } => {}
        }
    }
    hints
}

/// The hint for the file `path`, which has no call of git-std, although the `.hooks` file
/// of `hook` has commands.
fn missing_call(path: &Path, hook: &str) -> String {
    let entry = if path.is_dir() {
        "a directory"
    } else if !path.exists() {
        "a link without a target"
    } else if !path.is_file() {
        "not a regular file"
    } else if let Err(error) = std::fs::read(path) {
        return format!("cannot read .githooks/{hook}: {error}");
    } else {
        return format!(
            ".githooks/{hook} is a custom script, and its text has no call of \
             'git std hook run {hook}' \u{2014} if the commands of .githooks/{hook}.hooks do \
             not run, add 'git std hook run {hook} -- \"$@\"' to the script or remove the \
             commands; if the script runs them in a way that git-std cannot see, add the \
             comment '# git std hook run {hook}' at the end of the line that starts them"
        );
    };
    format!(
        ".githooks/{hook} is {entry}, so Git does not run the commands of .githooks/{hook}.hooks"
    )
}
