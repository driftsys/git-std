//! Find the "Unreleased" sections that this crate wrote.

use crate::hidden::in_code_block;
use crate::render::MAINTENANCE_NOTE;

/// The number of lines of the generated "Unreleased" section that starts with the
/// first line, without the empty lines after it.
///
/// The section ends at the first line that [`crate::render_version`] does not write
/// there, so text of the user below it is not part of the section. In no case
/// does it go past the next line that starts with `## `.
pub(crate) fn generated_section(lines: &[&str]) -> Option<usize> {
    if !is_generated_heading(lines.first()?) {
        return None;
    }
    let mut end = 1;
    let mut last = Line::Heading;
    let mut is_note = false;
    while let Some(blank) = lines[end..].iter().position(|line| !is_blank(line)) {
        let next = end + blank;
        let line = lines[next].trim_end();
        if is_section_heading(line) {
            break;
        }
        let kind = Line::of(line);
        if last.can_precede(kind, blank > 0, is_note) {
            is_note |= line == "### BREAKING CHANGES";
            last = kind;
            end = next + 1;
            continue;
        }
        // Older versions wrote the notes without indentation.
        if !is_note || last == Line::Definition || kind == Line::Group {
            break;
        }
        let Some(definition) = generated_definition(&lines[next..]) else {
            break;
        };
        last = Line::Definition;
        end = next + definition + 1;
    }
    Some(end)
}

/// Whether `line` starts a section: `## `, or a version in a heading of another
/// level, as other tools write it.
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
        } else if line.starts_with("- ") {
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

/// The position of the first link definition that this crate writes, if no other
/// section starts before it.
fn generated_definition(lines: &[&str]) -> Option<usize> {
    let next_section = lines.iter().position(|line| line.starts_with("## "));
    let lines = &lines[..next_section.unwrap_or(lines.len())];
    let hidden = in_code_block(lines);
    let position = (0..lines.len()).find(|&i| {
        !hidden[i] && (is_section_heading(lines[i]) || is_generated_definition(lines[i]))
    })?;
    is_generated_definition(lines[position]).then_some(position)
}

/// The label is "Unreleased" or the hash of a commit.
fn is_generated_definition(line: &str) -> bool {
    definition_label(line).is_some_and(|label| {
        label == "Unreleased"
            || (7..=40).contains(&label.len()) && label.bytes().all(|b| b.is_ascii_hexdigit())
    })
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
