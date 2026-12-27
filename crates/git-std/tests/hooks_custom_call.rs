//! The forms of a call of `git std hook run` that git-std finds in the text of a script of
//! the user, and what `git std doctor` says if it finds none.

mod hook_script_support;
mod init_support;

use hook_script_support::{healthy, hints, state, write_hook};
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
