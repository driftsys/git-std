/// All git hook types managed by git-std, in recommended install order.
pub const KNOWN_HOOKS: &[&str] = &[
    "pre-commit",
    "commit-msg",
    "pre-push",
    "post-commit",
    "prepare-commit-msg",
    "post-merge",
];

/// Generate the shim script content for a given hook name.
///
/// The shim delegates execution to `git std hook run <hook> -- <args>`,
/// passing through any arguments git provides after `--` so that clap's
/// `#[arg(last = true)]` can capture them.
///
/// # Example
///
/// ```
/// use standard_githooks::generate_shim;
///
/// let shim = generate_shim("pre-commit");
/// assert!(shim.contains("exec git std hook run pre-commit"));
/// ```
pub fn generate_shim(hook_name: &str) -> String {
    format!(
        "#!/bin/bash\n\
         # Managed by git-std — do not edit.\n\
         # Configure commands in .githooks/{hook_name}.hooks\n\
         exec git std hook run {hook_name} -- \"$@\"\n"
    )
}

/// The command in a shim that git-std wrote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShimVersion {
    /// `git std hook run`, as [`generate_shim`] writes it.
    Current,
    /// `git std hooks run`, which git-std no longer has.
    Outdated,
}

/// The version of the shim `text` for `hook_name`, or `None` if it is not a shim. The only
/// command of a shim is the one that git-std writes. A command that differs in any way
/// belongs to the user. The comments, the `#!` line and the line ends can differ.
pub fn shim_version(text: &str, hook_name: &str) -> Option<ShimVersion> {
    let mut commands = commands(text);
    let command = commands.next()?.trim_end_matches('\r');
    let version = if command == shim_command(hook_name) {
        ShimVersion::Current
    } else if command == outdated_command(hook_name) {
        ShimVersion::Outdated
    } else {
        return None;
    };
    commands.next().is_none().then_some(version)
}

/// The text of the shim `text` with the current command, and without a carriage return at
/// the end of a line. Everything else stays.
pub fn repair_shim(text: &str, hook_name: &str) -> String {
    let outdated = outdated_command(hook_name);
    let lines = text.split('\n').map(|line| {
        let line = line.trim_end_matches('\r');
        if line == outdated {
            shim_command(hook_name)
        } else {
            line.to_owned()
        }
    });
    lines.collect::<Vec<_>>().join("\n")
}

fn shim_command(hook_name: &str) -> String {
    format!("exec git std hook run {hook_name} -- \"$@\"")
}

fn outdated_command(hook_name: &str) -> String {
    format!("exec git std hooks run {hook_name} -- \"$@\"")
}

/// The lines of `script` that are not empty and not a comment, with a carriage return at
/// their end.
pub(crate) fn commands(script: &str) -> impl Iterator<Item = &str> {
    script
        .split('\n')
        .filter(|line| !line.trim().is_empty() && !line.trim_start().starts_with('#'))
}

/// Generate the `.hooks` template file content for a given hook name.
///
/// Includes a full header comment explaining the prefix system with examples.
/// For `commit-msg`, adds a default validation command that is active out of
/// the box.
pub fn generate_hooks_template(hook_name: &str) -> String {
    let fix_line = if hook_name == "pre-commit" {
        "#   ~  fix       auto-format staged files and re-stage (pre-commit only)\n\
         #                uses a stash dance to safely isolate staged content\n"
    } else {
        ""
    };
    let delete_line = if hook_name == "pre-push" {
        "#\n\
         # Commands are skipped when a push contains only ref deletions.\n\
         # Add [delete] after the prefix to also run on deletion-only pushes:\n\
         #   ! [delete] check-ref-policy\n"
    } else {
        ""
    };
    let arguments_line = match hook_name {
        "pre-commit" => {
            "# $@ contains the list of staged files, without deletions.\n\
             # Commands can use or ignore it.\n"
        }
        "pre-push" => {
            "# $1 is the remote name and $2 is the remote URL.\n\
             # $@ contains both arguments in the same order.\n\
             # Ref updates are replayed to every command on standard input.\n"
        }
        _ => "# $@ contains the arguments provided by Git.\n",
    };

    let default_commands = if hook_name == "commit-msg" {
        "! git std lint --file {msg}\n"
    } else {
        ""
    };

    format!(
        "# git-std hooks — {hook_name}.hooks\n\
         #\n\
         # Each line is a command run during the {hook_name} hook.\n\
         # Prefix controls behavior:\n\
         #\n\
         #   !  check     run command, block commit on failure\n\
         {fix_line}\
         #   ?  advisory  run command, never block commit\n\
         {delete_line}\
         #\n\
         {arguments_line}\
         #\n\
         # Examples:\n\
         #   ! cargo fmt --check   # fail if code is unformatted\n\
         #   ! cargo clippy        # lint workspace\n\
         #   ? cargo test          # run tests, never block commit\n\
         #\n\
         # Enable/disable this hook:\n\
         #   git std hook enable {hook_name}\n\
         #   git std hook disable {hook_name}\n\
         #\n\
         {default_commands}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shim_contains_exec_line() {
        let shim = generate_shim("pre-commit");
        assert!(shim.contains("exec git std hook run pre-commit -- \"$@\""));
    }

    #[test]
    fn pre_push_shim_forwards_git_arguments() {
        let shim = generate_shim("pre-push");
        assert!(shim.contains("exec git std hook run pre-push -- \"$@\""));
    }

    #[test]
    fn shim_has_managed_comment() {
        let shim = generate_shim("commit-msg");
        assert!(shim.contains("Managed by git-std"));
        assert!(shim.contains(".githooks/commit-msg.hooks"));
    }

    #[test]
    fn shim_version_ignores_comments_and_line_ends() {
        let current = generate_shim("pre-push");
        let outdated = current.replace("hook run", "hooks run");
        for (text, expected) in [
            (current.as_str(), Some(ShimVersion::Current)),
            (&current.replace('\n', "\r\n"), Some(ShimVersion::Current)),
            (
                &current.replace("do not edit", "mine"),
                Some(ShimVersion::Current),
            ),
            (&outdated, Some(ShimVersion::Outdated)),
            (&format!("{current}make lint\n"), None),
            (&format!("{current}{current}"), None),
            (&current.replace("exec ", ""), None),
            ("#!/bin/sh\n", None),
            ("", None),
        ] {
            assert_eq!(shim_version(text, "pre-push"), expected, "{text}");
            assert_eq!(shim_version(text, "pre-commit"), None, "{text}");
        }
    }

    #[test]
    fn hooks_template_has_header() {
        let t = generate_hooks_template("pre-commit");
        assert!(t.contains("pre-commit.hooks"));
        assert!(t.contains("!  check"));
        assert!(t.contains("~  fix"));
        assert!(t.contains("?  advisory"));
        assert!(t.contains(
            "# $@ contains the list of staged files, without deletions.\n\
             # Commands can use or ignore it.\n"
        ));
        for other_hook in ["provided by Git", "$1", "$2", "standard input", "[delete]"] {
            assert!(!t.contains(other_hook), "{other_hook}: {t}");
        }
    }

    /// A line that loses its `#` becomes a command that the hook runs.
    #[test]
    fn templates_have_no_commands_except_the_commit_msg_default() {
        for hook in KNOWN_HOOKS {
            let template = generate_hooks_template(hook);
            let commands: Vec<&str> = template
                .lines()
                .filter(|line| !line.is_empty() && !line.starts_with('#'))
                .collect();
            let expected: &[&str] = if *hook == "commit-msg" {
                &["! git std lint --file {msg}"]
            } else {
                &[]
            };
            assert_eq!(commands, expected, "{hook}");
        }
    }

    #[test]
    fn hooks_template_no_fix_line_for_non_precommit() {
        let t = generate_hooks_template("commit-msg");
        assert!(!t.contains("~  fix"));
    }

    #[test]
    fn commit_msg_template_has_default_check_command() {
        let t = generate_hooks_template("commit-msg");
        assert!(t.contains("! git std lint --file {msg}"));
    }

    #[test]
    fn non_commit_msg_template_has_no_default_commands() {
        let t = generate_hooks_template("pre-push");
        assert!(!t.contains("git std lint"));
    }

    #[test]
    fn pre_push_template_explains_the_delete_marker() {
        let template = generate_hooks_template("pre-push");
        assert!(template.contains("Commands are skipped when a push contains only ref deletions."));
        assert!(template.contains("! [delete] check-ref-policy"));
    }

    #[test]
    fn pre_push_template_explains_git_arguments_and_stdin() {
        let template = generate_hooks_template("pre-push");
        assert!(template.contains("$1 is the remote name and $2 is the remote URL"));
        assert!(template.contains("$@ contains both arguments in the same order"));
        assert!(template.contains("Ref updates are replayed to every command on standard input"));
        assert!(!template.contains("staged files"));
        assert!(!template.contains("provided by Git"));
    }

    #[test]
    fn generic_templates_explain_git_arguments() {
        for hook in KNOWN_HOOKS {
            if matches!(*hook, "pre-commit" | "pre-push") {
                continue;
            }
            let template = generate_hooks_template(hook);
            assert!(
                template.contains("# $@ contains the arguments provided by Git.\n"),
                "{hook}: {template}"
            );
            for other_hook in ["staged files", "$1", "$2", "standard input", "[delete]"] {
                assert!(!template.contains(other_hook), "{hook}: {template}");
            }
        }
    }

    #[test]
    fn known_hooks_contains_standard_hooks() {
        assert!(KNOWN_HOOKS.contains(&"pre-commit"));
        assert!(KNOWN_HOOKS.contains(&"commit-msg"));
        assert!(KNOWN_HOOKS.contains(&"pre-push"));
    }
}
