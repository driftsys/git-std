//! Shared diagnostic for commands that require a complete range.

pub(super) const CODE: &str = "GITSTD-HISTORY-INCOMPLETE";
pub(super) const HINT: &str = "this clone is shallow, so tags and commits can be missing: fetch them with git fetch --unshallow --tags";

pub(super) fn message(tag: Option<&str>) -> String {
    match tag {
        Some(tag) => format!("the history since {tag} is not complete"),
        None => "the history of this branch is not complete".into(),
    }
}
