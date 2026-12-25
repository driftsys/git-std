//! Find the "Unreleased" sections that this crate wrote.

use crate::render::{MAINTENANCE_NOTE, NOTES_HEADING};
use crate::title::names_a_release;

/// The number of lines of the generated "Unreleased" section that starts with the
/// first line, without the empty lines after it.
///
/// The section ends at the first line that [`crate::render_version`] does not write
/// there. Each entry of a group has the hash of its commit, and each link
/// definition has a label that the section uses, so other groups and definitions
/// are text of the user. In no case does the section go past the next line that
/// starts with `## `.
///
/// A list of breaking changes has no hashes, so it counts as generated if it has no
/// empty lines between its entries, or if `new` has breaking changes too. `new` is
/// the section that replaces it. The lines of its notes show which other lines are a
/// part of an old note.
pub(crate) fn generated_section(lines: &[&str], new: &str) -> Option<usize> {
    if !is_generated_heading(lines.first()?) {
        return None;
    }
    let mut end = 1;
    let mut last = Line::Heading;
    let mut is_note = false;
    // Each line of a note counts once, so equal text below the notes stays.
    let mut note_lines: Vec<&str> = new.lines().filter_map(note_line).collect();
    let is_in_new = |heading: &str| new.lines().any(|line| line == heading);
    while let Some(blank) = lines[end..].iter().position(|line| !is_blank(line)) {
        let next = end + blank;
        let line = lines[next].trim_end();
        // Older versions wrote the notes without indentation.
        let note_line = note_line(line).unwrap_or(line);
        let position = note_lines.iter().position(|other| *other == note_line);
        let is_note_line = is_note
            && last != Line::Definition
            && !line.starts_with("## ")
            && position.is_some_and(|position| {
                note_lines.remove(position);
                true
            });
        if is_note_line {
            last = Line::Continuation;
            end = next + 1;
            continue;
        }
        if is_section_heading(line) {
            break;
        }
        let kind = Line::of(line);
        let is_generated = match kind {
            Line::Group if line == NOTES_HEADING => {
                is_in_new(line) || is_tight_list(&lines[next + 1..])
            }
            // Other tools write releases with a heading of level 3.
            Line::Group => {
                is_group(&lines[next + 1..]) && (is_in_new(line) || !names_a_release(line))
            }
            Line::Item => is_note || has_hash(&lines[next..]),
            Line::Definition => {
                is_used(line, &lines[..end]) && !is_missing_without(line, &lines[next + 1..], new)
            }
            _ => true,
        };
        // A formatter can write empty lines between notes.
        let is_separated_note = is_note
            && kind == Line::Item
            && last != Line::Definition
            && new.lines().any(|new| new == line);
        if !is_generated || !(is_separated_note || last.can_precede(kind, blank > 0, is_note)) {
            break;
        }
        is_note |= line == NOTES_HEADING;
        last = kind;
        end = next + 1;
    }
    Some(end)
}

/// The text of a line of a note after the first one, without its indentation.
fn note_line(line: &str) -> Option<&str> {
    line.strip_prefix("  ").map(str::trim_end)
}

/// Whether a list without empty lines between its entries follows the heading of the
/// notes. git-std writes no other group below it.
fn is_tight_list(lines: &[&str]) -> bool {
    let is_item = |line: &str| Line::of(line.trim_end()) == Line::Item;
    let Some(first) = lines.iter().position(|line| !is_blank(line)) else {
        return false;
    };
    let is_loose = lines[first..]
        .windows(2)
        .take_while(|pair| is_blank(pair[1]) || is_item(pair[1]) || pair[1].starts_with("  "))
        .any(|pair| is_blank(pair[0]) && is_item(pair[1]));
    let next_heading = lines.iter().find(|line| line.starts_with('#'));
    let has_group_below =
        next_heading.is_some_and(|line| line.starts_with("### ") && !names_a_release(line));
    is_item(lines[first]) && !is_loose && !has_group_below
}

/// Whether an entry with a hash follows the heading of a group.
fn is_group(lines: &[&str]) -> bool {
    let entry = lines.iter().position(|line| !is_blank(line));
    entry.is_some_and(|entry| has_hash(&lines[entry..]))
}

/// Whether the entry that starts with the first line has the hash of a commit:
/// `(abc1234)`, or `([abc1234])` with a link.
fn has_hash(lines: &[&str]) -> bool {
    let is_entry = lines
        .first()
        .is_some_and(|line| Line::of(line.trim_end()) == Line::Item);
    let others = lines
        .iter()
        .skip(1)
        .take_while(|line| line.starts_with("  "));
    is_entry
        && lines.iter().take(1).chain(others).any(|line| {
            line.split_whitespace().any(|word| {
                let word = word.trim_end_matches(',');
                word.strip_prefix('(')
                    .and_then(|word| word.strip_suffix(')'))
                    .map(|word| {
                        let label = word
                            .strip_prefix('[')
                            .and_then(|word| word.strip_suffix(']'));
                        label.unwrap_or(word)
                    })
                    .is_some_and(is_hash)
            })
        })
}

/// Whether `lines` use the label of the link definition `line`.
fn is_used(line: &str, lines: &[&str]) -> bool {
    definition_label(line).is_some_and(|label| {
        let link = format!("[{label}]");
        lines.iter().any(|line| line.contains(&link))
    })
}

/// Whether the lines `after` the link definition `line` use its label, but neither
/// they nor the `new` section define it. The label of a heading, a commit or an
/// issue such as `#12` never counts, because git-std adds these definitions itself.
fn is_missing_without(line: &str, after: &[&str], new: &str) -> bool {
    let label = definition_label(line);
    if label.is_some_and(|label| label == "Unreleased" || label.starts_with('#') || is_hash(label))
    {
        return false;
    }
    let is_defined = after
        .iter()
        .copied()
        .chain(new.lines())
        .any(|other| definition_label(other) == label);
    is_used(line, after) && !is_defined
}

/// Whether `text` can be the hash of a commit.
fn is_hash(text: &str) -> bool {
    (7..=64).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Whether `line` starts a section: `## `, or a version in a heading of level 1
/// to 3, as other tools write it.
pub(crate) fn is_section_start(line: &str) -> bool {
    line.starts_with("## ") || is_version_heading(line)
}

/// Whether `line` is a heading of level 1 to 3 that starts with a version.
pub(crate) fn is_version_heading(line: &str) -> bool {
    let text = line.trim_start_matches('#');
    let Some(text) = text.strip_prefix(' ') else {
        return false;
    };
    let text = text.strip_prefix('[').unwrap_or(text);
    let text = text.strip_prefix('v').unwrap_or(text);
    let after_digits = text.trim_start_matches(|c: char| c.is_ascii_digit());
    let level = line.len() - line.trim_start_matches('#').len();
    (1..=3).contains(&level)
        && after_digits.len() < text.len()
        && after_digits
            .strip_prefix('.')
            .is_some_and(|minor| minor.starts_with(|c: char| c.is_ascii_digit()))
}

pub(crate) fn is_blank(line: &str) -> bool {
    line.trim().is_empty()
}

fn is_section_heading(line: &str) -> bool {
    line.starts_with("# ") || is_section_start(line)
}

/// What a line of a generated section can be.
#[derive(Clone, Copy, PartialEq)]
enum Line {
    Heading,
    /// A heading of level 3.
    Group,
    /// The first line of an entry.
    Item,
    /// Another line of an entry.
    Continuation,
    MaintenanceNote,
    /// The target of a link.
    Definition,
    Other,
}

impl Line {
    fn of(line: &str) -> Self {
        if line.starts_with("### ") {
            Self::Group
        } else if line == "-"
            || ["- ", "* ", "+ "]
                .iter()
                .any(|marker| line.starts_with(marker))
        {
            Self::Item
        } else if line.starts_with("  ") {
            Self::Continuation
        } else if line == MAINTENANCE_NOTE {
            Self::MaintenanceNote
        } else if definition_label(line).is_some() {
            Self::Definition
        } else {
            Self::Other
        }
    }

    /// Whether a generated section can have `next` after this line.
    fn can_precede(self, next: Self, has_blank_between: bool, is_note: bool) -> bool {
        let is_entry = matches!(self, Self::Item | Self::Continuation);
        match next {
            Self::Group => self != Self::Definition && !is_note,
            Self::Item if has_blank_between => self == Self::Group,
            Self::Item => is_entry,
            Self::Continuation => is_entry && (is_note || !has_blank_between),
            Self::MaintenanceNote => self == Self::Heading && has_blank_between,
            Self::Definition => true,
            Self::Heading | Self::Other => false,
        }
    }
}

fn definition_label(line: &str) -> Option<&str> {
    Some(line.strip_prefix('[')?.split_once("]: ")?.0)
}

/// Whether `line` is the heading that [`crate::render_version`] writes for
/// unreleased changes: with a date, and in brackets if it is a link.
///
/// A heading without a date is written by hand, as in "Keep a Changelog". A
/// heading with a date that a user wrote cannot be told apart.
fn is_generated_heading(line: &str) -> bool {
    let line = line.trim_end();
    ["## Unreleased (", "## [Unreleased] ("]
        .iter()
        .find_map(|start| line.strip_prefix(start)?.strip_suffix(')'))
        .is_some_and(|date| {
            date.len() == 10
                && date.bytes().enumerate().all(|(i, b)| match i {
                    4 | 7 => b == b'-',
                    _ => b.is_ascii_digit(),
                })
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_heading_has_a_number_with_a_dot() {
        for line in [
            "# 1.0",
            "## [1.2.3](https://x)",
            "### v0.1.0",
            "# [v10.0.1]",
        ] {
            assert!(is_version_heading(line), "{line}");
        }
        for line in [
            "#1.0",
            "#### 1.0.0",
            "1.0.0",
            "# 2026 news",
            "# Version 1.0",
            "# .1",
        ] {
            assert!(!is_version_heading(line), "{line}");
        }
    }
}
