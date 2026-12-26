mod assemble;
mod prompt;

use crate::ui;

/// Options passed from CLI flags to the commit flow.
pub struct CommitOptions {
    pub commit_type: Option<String>,
    pub scope: Option<String>,
    pub message: Option<String>,
    pub body: Option<String>,
    pub breaking: Option<String>,
    pub dry_run: bool,
    pub amend: bool,
    pub allow_empty: bool,
    pub sign: bool,
    pub all: bool,
    pub footer: Vec<String>,
    pub signoff: bool,
}

/// Run the commit flow: prompt (or use flags), format, validate, commit.
pub fn run_interactive(config: &crate::config::ProjectConfig, opts: &CommitOptions) -> i32 {
    let answers = match assemble::gather_answers(config, opts) {
        Ok(a) => a,
        Err(e) => {
            ui::error(&e.to_string());
            return 1;
        }
    };

    let commit = assemble::build_commit(answers);
    let message = standard_commit::format(&commit);

    if let Err(e) = standard_commit::parse(&message) {
        ui::error(&format!("assembled message is invalid: {e}"));
        return 1;
    }

    let max_length = standard_commit::LintConfig::default().max_header_length;
    if let Err(e) = standard_commit::check_header_length(&message, max_length) {
        ui::error(&e.to_string());
        // The text can come from the prompts.
        ui::info(&message);
        return 1;
    }

    if opts.dry_run {
        println!("{}", message.trim_end());
        return 0;
    }

    let dir = std::path::Path::new(".");

    // Stage all tracked modified files if --all is set.
    if opts.all
        && let Err(e) = crate::git::stage_tracked_modified(dir)
    {
        ui::error(&e.to_string());
        return 1;
    }

    let flags = crate::git::CommitFlags {
        amend: opts.amend,
        sign: opts.sign,
        allow_empty: opts.allow_empty,
    };
    let result = crate::git::commit_with_flags(dir, &message, &flags);

    match result {
        Ok(()) => {
            print_commit_result(dir, opts.amend);
            0
        }
        Err(e) => {
            ui::error(&e.to_string());
            1
        }
    }
}

/// Print a post-commit summary: short SHA, branch, and message subject.
fn print_commit_result(dir: &std::path::Path, amend: bool) {
    let sha = crate::git::head_oid(dir)
        .map(|s| s[..s.len().min(7)].to_string())
        .unwrap_or_else(|_| "???????".to_string());
    let branch = crate::git::current_branch(dir).unwrap_or_else(|_| "?".to_string());
    let action = if amend { "amended" } else { "committed" };
    ui::heading("", &format!("{action} [{branch} {sha}]"));
}

#[cfg(test)]
mod tests;
