//! The check for a revision range whose ends are in the wrong order, for
//! `git std lint --range` and `git std changelog --range`.

use std::path::Path;

use crate::ui;

/// Report that `range` has no commits, but `inverse` has.
pub(super) fn warn_reversed_range(range: &str, inverse: &str) {
    ui::warning(&format!("range '{range}' is empty"));
    ui::hint(&format!("did you mean '{inverse}'?"));
}

/// Return `range` with its endpoints swapped, when that inverse direction has
/// commits, which is what a range written backwards looks like.
///
/// Returns `None` when the range ends at the commit the working tree is on, by
/// any name — `HEAD`, `@`, a branch, or a tag. `<base>..HEAD` is the gate form,
/// and an empty result there means the checkout carries nothing of its own, as in
/// a worktree branched from an older `main`. In git that is the same state as
/// reversed endpoints, so only the endpoint order separates them, and a caller
/// who put the checkout on the right asked a question an empty answer answers
/// honestly.
///
/// Returns `None` in three further cases. An inverse that resolves but has no
/// commits is an ordinary empty range. A range with no `..` separator cannot be
/// inverted at all. An inverse git cannot resolve covers the symmetric-difference
/// form `a...b`, which splits into `a` and `.b` and inverts to `.b..a` — never a
/// valid ref, since a ref cannot start with a dot. Reporting that last form as
/// empty rather than reversed is the right answer: a symmetric difference is
/// empty in both directions.
pub(super) fn inverse_range_with_commits(dir: &Path, range: &str) -> Option<String> {
    let (from, to) = range.split_once("..")?;

    if names_head(dir, to) {
        return None;
    }

    let inverse = format!("{to}..{from}");
    match crate::git::range_has_commits(dir, &inverse) {
        Ok(true) => Some(inverse),
        _ => None,
    }
}

/// Return `true` when `spec` names the commit the working tree is on, whatever
/// kind of ref points at it.
///
/// Both sides are peeled to a commit with `^{commit}`, because an annotated tag
/// resolves to a tag object rather than to the commit it points at, and
/// `git std bump` creates annotated tags. An omitted endpoint counts, because
/// git reads one as `HEAD`. A spec git cannot resolve does not, so an unusual
/// endpoint keeps the reversed check.
fn names_head(dir: &Path, spec: &str) -> bool {
    let spec = if spec.is_empty() { "HEAD" } else { spec };
    match (
        crate::git::resolve_rev(dir, &format!("{spec}^{{commit}}")),
        crate::git::resolve_rev(dir, "HEAD^{commit}"),
    ) {
        (Ok(endpoint), Ok(head)) => endpoint == head,
        _ => false,
    }
}
