/// The execution mode for a hook command.
///
/// Controls what happens when the command exits with a non-zero status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prefix {
    /// No explicit prefix — uses the hook's default execution mode.
    Default,
    /// `!` prefix — abort the hook immediately on failure.
    FailFast,
    /// `?` prefix — report as a warning, never cause the hook to fail.
    Advisory,
    /// `~` prefix — auto-format staged files and re-stage (pre-commit only).
    /// In other hooks, treated as `!` with a warning.
    Fix,
}

/// A single command parsed from a `.githooks/<hook>.hooks` file.
///
/// Each non-blank, non-comment line in a hooks file produces one
/// `HookCommand`. The line format is:
///
/// ```text
/// [prefix]command [arguments] [glob]
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HookCommand {
    /// The execution mode prefix (`!`, `~`, `?`, or none).
    pub prefix: Prefix,
    /// The command text (without prefix or [`glob`](Self::glob)), possibly
    /// beginning with a marker interpreted by the caller.
    pub command: String,
    /// Optional trailing glob pattern that restricts the command to matching
    /// staged or tracked files.
    pub glob: Option<String>,
}

/// Parse the text content of a `.githooks/<hook>.hooks` file.
///
/// Blank lines and comment lines (starting with `#`) are skipped.
/// Each remaining line is parsed into a [`HookCommand`] with its
/// prefix, command text, and optional trailing glob pattern.
///
/// # Example
///
/// ```
/// use standard_githooks::{parse, Prefix};
///
/// let input = "# Formatting\ndprint check\n!cargo clippy --workspace -- -D warnings *.rs\n? detekt --input modules/ *.kt\n";
///
/// let commands = parse(input);
/// assert_eq!(commands.len(), 3);
/// assert_eq!(commands[0].prefix, Prefix::Default);
/// assert_eq!(commands[0].command, "dprint check");
/// assert_eq!(commands[0].glob, None);
///
/// assert_eq!(commands[1].prefix, Prefix::FailFast);
/// assert_eq!(commands[1].command, "cargo clippy --workspace -- -D warnings");
/// assert_eq!(commands[1].glob, Some("*.rs".to_string()));
///
/// assert_eq!(commands[2].prefix, Prefix::Advisory);
/// assert_eq!(commands[2].command, "detekt --input modules/");
/// assert_eq!(commands[2].glob, Some("*.kt".to_string()));
/// ```
pub fn parse(content: &str) -> Vec<HookCommand> {
    content
        .lines()
        .filter_map(|line| parse_line(line.trim()))
        .collect()
}

/// Parse the text content of a hooks file whose lines have no glob filter,
/// such as the lifecycle hooks of `git std bump`.
///
/// Works like [`parse`], but a trailing pattern stays in the command text as an
/// argument. [`HookCommand::glob`] is always `None`.
///
/// # Example
///
/// ```
/// use standard_githooks::parse_unfiltered;
///
/// let commands = parse_unfiltered("! git add dist/*\n");
/// assert_eq!(commands[0].command, "git add dist/*");
/// assert_eq!(commands[0].glob, None);
/// ```
pub fn parse_unfiltered(content: &str) -> Vec<HookCommand> {
    content
        .lines()
        .filter_map(|line| split_line(line.trim()))
        .map(|(prefix, command)| HookCommand {
            prefix,
            command: command.to_string(),
            glob: None,
        })
        .collect()
}

/// Parse a single trimmed line into a `HookCommand`, or `None` if the
/// line is blank or a comment.
fn parse_line(line: &str) -> Option<HookCommand> {
    let (prefix, rest) = split_line(line)?;
    let (command, glob) = extract_glob(rest);

    Some(HookCommand {
        prefix,
        command: command.to_string(),
        glob,
    })
}

/// Split a trimmed line into its prefix and the remaining trimmed text, or
/// return `None` if the line is blank or a comment.
fn split_line(line: &str) -> Option<(Prefix, &str)> {
    if line.is_empty() || line.starts_with('#') {
        return None;
    }

    let (prefix, rest) = extract_prefix(line);
    Some((prefix, rest.trim()))
}

/// Extract the prefix character and return the remaining text.
fn extract_prefix(line: &str) -> (Prefix, &str) {
    if let Some(rest) = line.strip_prefix('!') {
        (Prefix::FailFast, rest)
    } else if let Some(rest) = line.strip_prefix('?') {
        (Prefix::Advisory, rest)
    } else if let Some(rest) = line.strip_prefix('~') {
        (Prefix::Fix, rest)
    } else {
        (Prefix::Default, line)
    }
}

/// Split an optional `[delete]` marker from parsed command text.
///
/// The marker follows the hook command's optional execution-mode prefix, which
/// [`parse`] removes before storing [`HookCommand::command`].
pub fn split_delete_marker(command: &str) -> (bool, &str) {
    if let Some(rest) = command.strip_prefix("[delete]")
        && (rest.is_empty() || rest.starts_with(char::is_whitespace))
    {
        (true, rest.trim_start())
    } else {
        (false, command)
    }
}

/// Extract an optional trailing glob pattern from the command text.
///
/// A glob is the last whitespace-separated token on the line, but only
/// if it looks like a file-matching pattern (contains `*`, `[`, or
/// brace expansion like `*.{js,ts}`). Quoted tokens and substitution
/// tokens like `{msg}` are not treated as globs.
fn extract_glob(text: &str) -> (&str, Option<String>) {
    // Split at the last whitespace boundary
    if let Some(pos) = text.rfind(|c: char| c.is_ascii_whitespace()) {
        let last_token = &text[pos + 1..];
        if !last_token.starts_with('"') && is_glob(last_token) {
            let command = text[..pos].trim_end();
            return (command, Some(last_token.to_string()));
        }
    }
    (text, None)
}

/// Check whether a token looks like a glob pattern.
///
/// Recognises `*` and `[` as glob metacharacters. Brace expansion
/// (`{a,b}`) counts only when the braces contain a comma, so that
/// substitution tokens like `{msg}` are not mistaken for globs.
fn is_glob(token: &str) -> bool {
    if token.contains('*') || token.contains('[') {
        return true;
    }
    // Brace expansion requires a comma inside braces
    if let Some(open) = token.find('{')
        && let Some(close) = token[open..].find('}')
    {
        let inner = &token[open + 1..open + close];
        return inner.contains(',');
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_lines_are_skipped() {
        let commands = parse("\n\n  \n");
        assert!(commands.is_empty());
    }

    #[test]
    fn comment_lines_are_skipped() {
        let commands = parse("# This is a comment\n  # indented comment\n");
        assert!(commands.is_empty());
    }

    #[test]
    fn parse_unfiltered_keeps_the_pattern_and_the_spaces_in_the_command() {
        let commands = parse_unfiltered("# comment\n\n?  echo 'a   [b]'\n~ git add *.{js,ts}\n");
        assert_eq!(commands.len(), 2);
        assert_eq!(commands[0].prefix, Prefix::Advisory);
        assert_eq!(commands[0].command, "echo 'a   [b]'");
        assert_eq!(commands[0].glob, None);
        assert_eq!(commands[1].prefix, Prefix::Fix);
        assert_eq!(commands[1].command, "git add *.{js,ts}");
        assert_eq!(commands[1].glob, None);
    }

    #[test]
    fn simple_command_no_prefix_no_glob() {
        let commands = parse("dprint check\n");
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].prefix, Prefix::Default);
        assert_eq!(commands[0].command, "dprint check");
        assert_eq!(commands[0].glob, None);
    }

    #[test]
    fn fail_fast_prefix() {
        let commands = parse("!cargo build --workspace\n");
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].prefix, Prefix::FailFast);
        assert_eq!(commands[0].command, "cargo build --workspace");
        assert_eq!(commands[0].glob, None);
    }

    #[test]
    fn advisory_prefix() {
        let commands = parse("? detekt --input modules/ *.kt\n");
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].prefix, Prefix::Advisory);
        assert_eq!(commands[0].command, "detekt --input modules/");
        assert_eq!(commands[0].glob, Some("*.kt".to_string()));
    }

    #[test]
    fn advisory_prefix_no_space() {
        let commands = parse("?detekt --input modules/ *.kt\n");
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].prefix, Prefix::Advisory);
        assert_eq!(commands[0].command, "detekt --input modules/");
        assert_eq!(commands[0].glob, Some("*.kt".to_string()));
    }

    #[test]
    fn trailing_glob_pattern() {
        let commands = parse("cargo clippy --workspace -- -D warnings *.rs\n");
        assert_eq!(commands.len(), 1);
        assert_eq!(
            commands[0].command,
            "cargo clippy --workspace -- -D warnings"
        );
        assert_eq!(commands[0].glob, Some("*.rs".to_string()));
    }

    #[test]
    fn command_with_arguments_no_glob() {
        let commands = parse("prettier --check \"**/*.md\"\n");
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].command, "prettier --check \"**/*.md\"");
    }

    #[test]
    fn command_with_msg_substitution() {
        let commands = parse("! git std lint --file {msg}\n");
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].prefix, Prefix::FailFast);
        assert_eq!(commands[0].command, "git std lint --file {msg}");
        assert_eq!(commands[0].glob, None);
    }

    #[test]
    fn mixed_content() {
        let input = "\
# ── Formatting ────────────────────────────
dprint check
prettier --check \"**/*.md\"

# ── Rust ──────────────────────────────────
cargo clippy --workspace -- -D warnings *.rs
cargo test --workspace --lib *.rs

# ── Android ───────────────────────────────
? detekt --input modules/ *.kt
";
        let commands = parse(input);
        assert_eq!(commands.len(), 5);

        assert_eq!(commands[0].prefix, Prefix::Default);
        assert_eq!(commands[0].command, "dprint check");
        assert_eq!(commands[0].glob, None);

        assert_eq!(commands[1].prefix, Prefix::Default);
        assert_eq!(commands[1].command, "prettier --check \"**/*.md\"");
        assert_eq!(commands[1].glob, None);

        assert_eq!(commands[2].prefix, Prefix::Default);
        assert_eq!(
            commands[2].command,
            "cargo clippy --workspace -- -D warnings"
        );
        assert_eq!(commands[2].glob, Some("*.rs".to_string()));

        assert_eq!(commands[3].prefix, Prefix::Default);
        assert_eq!(commands[3].command, "cargo test --workspace --lib");
        assert_eq!(commands[3].glob, Some("*.rs".to_string()));

        assert_eq!(commands[4].prefix, Prefix::Advisory);
        assert_eq!(commands[4].command, "detekt --input modules/");
        assert_eq!(commands[4].glob, Some("*.kt".to_string()));
    }

    #[test]
    fn commit_msg_hooks_file() {
        let input = "! git std lint --file {msg}\n";
        let commands = parse(input);
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].prefix, Prefix::FailFast);
        assert_eq!(commands[0].command, "git std lint --file {msg}");
        assert_eq!(commands[0].glob, None);
    }

    #[test]
    fn glob_with_brackets() {
        let commands = parse("lint src/[a-z]*.rs\n");
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].command, "lint");
        assert_eq!(commands[0].glob, Some("src/[a-z]*.rs".to_string()));
    }

    #[test]
    fn glob_with_braces() {
        let commands = parse("check *.{js,ts}\n");
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].command, "check");
        assert_eq!(commands[0].glob, Some("*.{js,ts}".to_string()));
    }

    #[test]
    fn single_word_command() {
        let commands = parse("lint\n");
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].command, "lint");
        assert_eq!(commands[0].glob, None);
    }

    #[test]
    fn whitespace_handling() {
        let commands = parse("  cargo test  \n");
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].command, "cargo test");
        assert_eq!(commands[0].glob, None);
    }

    #[test]
    fn empty_input() {
        let commands = parse("");
        assert!(commands.is_empty());
    }

    #[test]
    fn prefix_display_coverage() {
        assert_ne!(Prefix::Default, Prefix::FailFast);
        assert_ne!(Prefix::Default, Prefix::Advisory);
        assert_ne!(Prefix::FailFast, Prefix::Advisory);
    }

    // --- Edge-case tests (#115) ---

    #[test]
    fn prefix_only_bang_produces_empty_command() {
        let commands = parse("!\n");
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].prefix, Prefix::FailFast);
        assert_eq!(commands[0].command, "");
        assert_eq!(commands[0].glob, None);
    }

    #[test]
    fn prefix_only_question_mark_produces_empty_command() {
        let commands = parse("?\n");
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].prefix, Prefix::Advisory);
        assert_eq!(commands[0].command, "");
        assert_eq!(commands[0].glob, None);
    }

    #[test]
    fn whitespace_only_lines_are_skipped() {
        let commands = parse("   \n\t\n  \t  \n");
        assert!(commands.is_empty());
    }

    #[test]
    fn lines_with_only_tabs() {
        let commands = parse("\t\t\t\n");
        assert!(commands.is_empty());
    }

    #[test]
    fn malformed_glob_no_star_or_bracket() {
        // A trailing token without glob metacharacters is treated as part
        // of the command, not a glob.
        let commands = parse("cargo test src/main.rs\n");
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].command, "cargo test src/main.rs");
        assert_eq!(commands[0].glob, None);
    }

    #[test]
    fn braces_without_comma_are_not_glob() {
        // `{msg}` has no comma, so it's not treated as a brace-expansion glob.
        let commands = parse("echo {msg}\n");
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].command, "echo {msg}");
        assert_eq!(commands[0].glob, None);
    }

    #[test]
    fn braces_with_comma_are_glob() {
        let commands = parse("lint src/*.{js,ts}\n");
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].command, "lint");
        assert_eq!(commands[0].glob, Some("src/*.{js,ts}".to_string()));
    }

    #[test]
    fn empty_braces_are_not_glob() {
        let commands = parse("echo {}\n");
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].command, "echo {}");
        assert_eq!(commands[0].glob, None);
    }

    #[test]
    fn prefix_with_space_before_command() {
        // `! ` (prefix + space) should work the same as `!`
        let commands = parse("! cargo test\n");
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].prefix, Prefix::FailFast);
        assert_eq!(commands[0].command, "cargo test");
    }

    #[test]
    fn comment_after_whitespace() {
        // Indented comment should still be skipped.
        let commands = parse("    # indented comment\n");
        assert!(commands.is_empty());
    }

    #[test]
    fn mixed_edge_cases() {
        let input = "\n\
            !\n\
            ?\n\
            #comment\n\
            \n\
            cargo test\n\
            \t\n";
        let commands = parse(input);
        assert_eq!(commands.len(), 3);
        assert_eq!(commands[0].prefix, Prefix::FailFast);
        assert_eq!(commands[0].command, "");
        assert_eq!(commands[1].prefix, Prefix::Advisory);
        assert_eq!(commands[1].command, "");
        assert_eq!(commands[2].prefix, Prefix::Default);
        assert_eq!(commands[2].command, "cargo test");
    }

    // --- Fix prefix (~) tests (#197) ---

    #[test]
    fn fix_prefix_with_space() {
        let commands = parse("~ cargo fmt\n");
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].prefix, Prefix::Fix);
        assert_eq!(commands[0].command, "cargo fmt");
        assert_eq!(commands[0].glob, None);
    }

    #[test]
    fn fix_prefix_no_space() {
        let commands = parse("~cargo fmt\n");
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].prefix, Prefix::Fix);
        assert_eq!(commands[0].command, "cargo fmt");
        assert_eq!(commands[0].glob, None);
    }

    #[test]
    fn fix_prefix_with_glob() {
        let commands = parse("~ dprint fmt *.rs\n");
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].prefix, Prefix::Fix);
        assert_eq!(commands[0].command, "dprint fmt");
        assert_eq!(commands[0].glob, Some("*.rs".to_string()));
    }

    #[test]
    fn fix_prefix_only_produces_empty_command() {
        let commands = parse("~\n");
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].prefix, Prefix::Fix);
        assert_eq!(commands[0].command, "");
        assert_eq!(commands[0].glob, None);
    }

    #[test]
    fn fix_prefix_distinct_from_others() {
        assert_ne!(Prefix::Fix, Prefix::Default);
        assert_ne!(Prefix::Fix, Prefix::FailFast);
        assert_ne!(Prefix::Fix, Prefix::Advisory);
    }

    #[test]
    fn fix_prefix_in_mixed_content() {
        let input = "! cargo clippy\n~ cargo fmt\n? cargo test\n";
        let commands = parse(input);
        assert_eq!(commands.len(), 3);
        assert_eq!(commands[0].prefix, Prefix::FailFast);
        assert_eq!(commands[1].prefix, Prefix::Fix);
        assert_eq!(commands[2].prefix, Prefix::Advisory);
    }

    #[test]
    fn delete_marker_is_parsed_after_the_failure_prefix() {
        let commands = parse("! [delete] check-ref-policy\n");
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].prefix, Prefix::FailFast);
        let (has_delete_marker, command) = split_delete_marker(&commands[0].command);
        assert!(has_delete_marker);
        assert_eq!(command, "check-ref-policy");
        assert_eq!(commands[0].glob, None);
    }

    #[test]
    fn delete_marker_is_parsed_with_default_and_advisory_prefixes() {
        let commands = parse("[delete] default-check\n? [delete] advisory-check\n");

        assert_eq!(commands[0].prefix, Prefix::Default);
        assert_eq!(
            split_delete_marker(&commands[0].command),
            (true, "default-check")
        );
        assert_eq!(commands[1].prefix, Prefix::Advisory);
        assert_eq!(
            split_delete_marker(&commands[1].command),
            (true, "advisory-check")
        );
    }

    #[test]
    fn hook_command_keeps_its_public_field_shape() {
        let command = HookCommand {
            prefix: Prefix::Default,
            command: "check".to_string(),
            glob: None,
        };

        assert_eq!(command.command, "check");
    }
}
