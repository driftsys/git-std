//! Lint a message that is read from a file or from standard input.

use std::io::{IsTerminal, Read};
use std::path::Path;

use standard_commit::LintConfig;

use super::{run, sarif};
use crate::app::LintOutputFormat;
use crate::contract::{Diagnostic, print_json_error};
use crate::ui;

/// Read a commit message from a file, strip comment lines, and validate.
pub fn run_file(path: &Path, lint_config: Option<&LintConfig>, format: LintOutputFormat) -> i32 {
    let content = match std::fs::read_to_string(path) {
        Ok(c) => c,
        Err(e) => {
            let message = format!("cannot read {}: {e}", path.display());
            return input_error("GITSTD-IO-READ", &message, format);
        }
    };
    let message = strip_comments(&content);
    run(&message, lint_config, format)
}

/// Read a commit message from standard input and validate it like an inline
/// message, without its trailing newlines.
///
/// Fails with exit code 2 when standard input is a terminal, and when it cannot
/// be read as UTF-8 text.
pub fn run_stdin(lint_config: Option<&LintConfig>, format: LintOutputFormat) -> i32 {
    let stdin = std::io::stdin();
    if stdin.is_terminal() {
        let message = "standard input is a terminal: pipe the commit message to 'git std lint -'";
        return input_error("GITSTD-INVALID-ARGUMENT", message, format);
    }
    let mut content = String::new();
    if let Err(e) = stdin.lock().read_to_string(&mut content) {
        let message = format!("cannot read standard input: {e}");
        return input_error("GITSTD-IO-READ", &message, format);
    }
    run(content.trim_end_matches(['\r', '\n']), lint_config, format)
}

/// Report that there is no message to validate. Returns the exit code.
fn input_error(code: &'static str, message: &str, format: LintOutputFormat) -> i32 {
    match format {
        LintOutputFormat::Json => print_json_error(Diagnostic::operational(code, message)),
        LintOutputFormat::Sarif => sarif::emit_operational(code, message),
        LintOutputFormat::Text => {
            ui::error(message);
            2
        }
    }
}

/// Strip lines starting with `#` (git comment convention).
fn strip_comments(content: &str) -> String {
    content
        .lines()
        .filter(|line| !line.starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_comments_removes_hash_lines() {
        let input = "feat: add login\n# This is a comment\n\nBody text\n# Another comment";
        let result = strip_comments(input);
        assert_eq!(result, "feat: add login\n\nBody text");
    }

    #[test]
    fn strip_comments_preserves_non_comment_lines() {
        let input = "fix: handle error\n\nSome body";
        let result = strip_comments(input);
        assert_eq!(result, input);
    }
}
