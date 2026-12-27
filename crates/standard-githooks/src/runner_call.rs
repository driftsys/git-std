//! The calls of `git std hook run` in the text of a hook script.

use crate::shim::{commands, shim_version};

/// Whether a line of `script` that is not a comment contains a call of `git std hook run`
/// for `hook_name`. The name can also come from a variable or from a command. This does
/// not tell whether the script reaches the line, or which value the variable has.
pub fn calls_runner(script: &str, hook_name: &str) -> bool {
    !runner_calls(script, hook_name).is_empty()
}

/// Whether the command of a shim, or a line of a script that calls `git std hook run` for
/// `hook_name`, ends with a carriage return. It becomes a part of the last argument.
pub fn has_carriage_return_after_command(script: &str, hook_name: &str) -> bool {
    if shim_version(script, hook_name).is_some() {
        commands(script).any(|line| line.ends_with('\r'))
    } else {
        let calls = runner_calls(script, hook_name);
        calls.iter().any(|line| line.contains('\r'))
    }
}

/// The lines of `script` that call `git std hook run` for `hook_name`. A line that ends
/// with a backslash continues on the next line.
fn runner_calls(script: &str, hook_name: &str) -> Vec<String> {
    let mut joined = String::new();
    for line in commands(script) {
        let end = line.trim_end_matches('\r');
        if let Some(start) = end.strip_suffix('\\') {
            joined.push_str(start);
            joined.push_str(&line[end.len()..]);
        } else {
            joined.push_str(line);
            joined.push('\n');
        }
    }
    let lines = joined.split('\n').filter(|line| is_call(line, hook_name));
    lines.map(str::to_owned).collect()
}

fn is_call(line: &str, hook_name: &str) -> bool {
    let words: Vec<&str> = line.split_whitespace().collect();
    let binary = words.iter().position(|word| word.contains("git-std"));
    // As in `"$(command -v git)"`: closing quotes and brackets are not a part of the name.
    let closing = ['"', '\'', ')', '}', '`'];
    let git = words
        .iter()
        .position(|word| word.trim_end_matches(closing).ends_with("git"));
    let subcommand = git.and_then(|git| (git + 1..words.len()).find(|i| words[*i] == "std"));
    let Some(tool) = binary.into_iter().chain(subcommand).min() else {
        return false;
    };
    let after_tool = &words[tool + 1..];
    let mut hooks = (0..after_tool.len()).filter(|i| after_tool[*i] == "hook");
    hooks.any(|hook| {
        let ["run", after_run @ ..] = without_options(&after_tool[hook + 1..]) else {
            return false;
        };
        let name = without_options(after_run).first();
        name.is_some_and(|name| can_name(name, hook_name))
    })
}

/// `words` without the options of `hook run` at its start: `--color` and `--format`, each
/// with its value as the next word or after `=`.
fn without_options<'a, 'b>(mut words: &'b [&'a str]) -> &'b [&'a str] {
    loop {
        words = match words {
            ["--color" | "--format", _value, rest @ ..] => rest,
            [option, rest @ ..]
                if option.starts_with("--color=") || option.starts_with("--format=") =>
            {
                rest
            }
            _ => return words,
        };
    }
}

/// Whether the shell word `word` is the name of the hook, or gets its value from a variable
/// or a command.
fn can_name(word: &str, hook_name: &str) -> bool {
    let is_part_of_name = |c: char| c.is_alphanumeric() || c == '-' || c == '_';
    let rest = word.trim_start_matches(['"', '\'']).strip_prefix(hook_name);
    word.contains(['$', '`']) || rest.is_some_and(|rest| !rest.starts_with(is_part_of_name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calls_runner_needs_the_whole_name_outside_of_a_comment() {
        for (script, expected) in [
            ("make lint; git std hook run pre-commit", true),
            ("git-std hook run pre-commit -- \"$@\"", true),
            ("(git std hook run pre-commit)", true),
            (
                "git std hook run pre-commit-x; git std hook run pre-commit",
                true,
            ),
            ("git std hook run pre-commit-x", false),
            ("git std hook run pre-commit_x", false),
            ("  # git std hook run pre-commit", false),
            ("git std hooks run pre-commit", false),
            ("git std hook run commit-msg", false),
        ] {
            assert_eq!(calls_runner(script, "pre-commit"), expected, "{script}");
        }
    }

    #[test]
    fn calls_runner_accepts_other_forms_of_the_call() {
        let wrong: Vec<_> = [
            ("git std hook run \"$(basename \"$0\")\" -- \"$@\"", true),
            ("git std hook run \"pre-commit\" -- \"$@\"", true),
            ("git std hook run 'pre-commit'", true),
            ("git std hook run $hook", true),
            ("git std hook run ${hook}", true),
            ("git std hook run `basename $0`", true),
            ("git std --color never hook run pre-commit", true),
            ("git  std  hook  run  pre-commit", true),
            ("git\tstd\thook\trun\tpre-commit", true),
            ("git std hook run \\\n  pre-commit", true),
            ("git std hook run \\\r\n  pre-commit\r\n", true),
            ("git -C . std hook run pre-commit", true),
            ("/usr/bin/git std hook run pre-commit", true),
            // The first word that ends with `git` counts, not a later one.
            ("git std hook run pre-commit && git status", true),
            // A word that contains `git-std`, here with a closing quote.
            ("\"$HOME/bin/git-std\" hook run pre-commit", true),
            ("./bin/git-std --color never hook run pre-commit", true),
            (
                "git std hook run commit-msg; git std hook run pre-commit",
                true,
            ),
            ("git hook run pre-commit", false),
            ("git hook run pre-commit; git std lint", false),
            ("git std hook run \"pre-commit-x\"", false),
            ("git std hook list; run pre-commit", false),
            ("git std hook run", false),
            ("git std hook run\npre-commit", false),
            ("git std hook run -- pre-commit", false),
            ("\"$GIT_STD\" hook run pre-commit", false),
            // Closing quotes and brackets at the end of the word `git` do not count.
            ("\"/usr/bin/git\" std hook run pre-commit -- \"$@\"", true),
            ("\"$(command -v git)\" std hook run pre-commit", true),
            ("'git' std hook run pre-commit", true),
            ("${GIT:-git} std hook run pre-commit", true),
            ("`which git` std hook run pre-commit", true),
            ("\"$GIT\" std hook run pre-commit", false),
            // The options of `hook run`, each with its value.
            ("git std hook run --format json pre-commit -- \"$@\"", true),
            ("git std hook run --color never pre-commit", true),
            ("git std hook run --color=never pre-commit", true),
            ("git std hook --color never run pre-commit", true),
            (
                "git std hook --format=json run --color never pre-commit",
                true,
            ),
            (
                "git std hook run --format json \"$(basename \"$0\")\"",
                true,
            ),
            ("git std hook run --format json commit-msg", false),
            ("git std hook run --verbose pre-commit", false),
            // The name is the value of the option.
            ("git std hook run --color pre-commit", false),
            ("git std hook run --format json", false),
            ("# git std hook run $hook", false),
            ("# comment \\\ngit std hook run pre-commit", true),
            ("true # git std hook run pre-commit", true),
            ("git-std hook run pre-commit; git std lint", true),
            ("git std hook run pre-commit; echo git-std", true),
        ]
        .into_iter()
        .filter(|(script, expected)| calls_runner(script, "pre-commit") != *expected)
        .collect();
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// The carriage return can be in each line of a call.
    #[test]
    fn a_carriage_return_before_a_continuation_counts() {
        for (script, expected) in [
            ("git std hook run \\\r\n  pre-commit\n", true),
            ("git std hook run \\\n  pre-commit\r\n", true),
            ("git std hook run \\\n  pre-commit\n", false),
            ("make lint\r\ngit std hook run pre-commit\n", false),
        ] {
            let found = has_carriage_return_after_command(script, "pre-commit");
            assert_eq!(found, expected, "{script:?}");
        }
    }
}
