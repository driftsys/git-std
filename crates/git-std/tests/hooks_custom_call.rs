//! The forms of a call of `git std hook run` that git-std finds in the text of a script of
//! the user, and what `git std doctor` says if it finds none.

mod hook_script_support;
mod init_support;

use hook_script_support::{healthy, hints, state, std_in, write_hook};
use init_support::write;

/// A repository with `script` as the hook `pre-commit`, and a command for the hook.
fn with_script(script: &str) -> tempfile::TempDir {
    let repo = healthy();
    write(repo.path(), ".githooks/pre-commit.hooks", "! true\n");
    write_hook(repo.path(), "pre-commit", script);
    repo
}

#[test]
fn a_call_with_quotes_or_brackets_around_the_program_is_found() {
    let repo = with_script("#!/bin/sh\n\"$(command -v git)\" std hook run pre-commit -- \"$@\"\n");
    let expected = ("custom script".to_owned(), true);
    assert_eq!(state(repo.path(), "pre-commit"), expected);
    assert_eq!(hints(repo.path()), [""; 0]);
}

#[test]
fn a_call_with_an_option_before_the_name_is_found() {
    let repo = with_script("#!/bin/sh\ngit std hook run --format json pre-commit -- \"$@\"\n");
    let expected = ("custom script".to_owned(), true);
    assert_eq!(state(repo.path(), "pre-commit"), expected);
    assert_eq!(hints(repo.path()), [""; 0]);
}

/// The file that the script reads has the call. git-std reads only the text of the script.
const COMMON: &str = "git std hook run pre-commit -- \"$@\"\n";

#[test]
fn doctor_names_the_comment_for_a_call_that_the_text_does_not_show() {
    let repo = with_script("#!/bin/sh\n. \"$(dirname \"$0\")/common.sh\"\n");
    let root = repo.path();
    write(root, ".githooks/common.sh", COMMON);

    let (code, _, output) = std_in(root, &["doctor"]);

    assert_eq!(code, 1, "{output}");
    let found = hints(root);
    assert_eq!(found.len(), 1, "{found:#?}");
    for part in [
        "its text has no call of 'git std hook run pre-commit'",
        "add the comment '# git std hook run pre-commit' at the end of the line that starts them",
    ] {
        assert!(found[0].contains(part), "{part}: {found:#?}");
    }
}

#[test]
fn a_comment_at_the_end_of_a_line_states_that_the_script_runs_the_commands() {
    let line = ". \"$(dirname \"$0\")/common.sh\"  # git std hook run pre-commit";
    let repo = with_script(&format!("#!/bin/sh\n{line}\n"));
    let root = repo.path();
    write(root, ".githooks/common.sh", COMMON);

    let expected = ("custom script".to_owned(), true);
    assert_eq!(state(root, "pre-commit"), expected);
    let found = hints(root);
    let about_the_hook = |hint: &&String| hint.contains(".githooks/pre-commit");
    assert_eq!(found.iter().filter(about_the_hook).count(), 0, "{found:#?}");
}
