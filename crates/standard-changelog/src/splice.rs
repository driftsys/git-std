//! Insert a rendered section into an existing changelog.

use crate::hidden::in_code_block_or_comment;
use crate::link::without_v;
use crate::targets::{definition_label, needed};
use crate::title::{front_matter, title_end};
use crate::unreleased::{generated_section, is_blank, is_generated_heading, is_section_start};

/// Insert `section` directly below the title of `existing`, and remove the
/// generated "Unreleased" sections at the top. All other text stays as it is,
/// except empty lines around these places. A file without a title gets `title`.
pub(crate) fn splice(existing: &str, section: &str, title: &str) -> String {
    if let Some(text) = existing.strip_prefix('\u{feff}') {
        // The byte order mark is not part of the first line.
        return format!("\u{feff}{}", splice(text, section, title));
    }
    let lines: Vec<&str> = existing.split_inclusive('\n').collect();
    let line_end = match lines.first() {
        Some(line) if line.ends_with("\r\n") => "\r\n",
        _ => "\n",
    };
    let generated = |text: &str| text.replace('\n', line_end);

    let front_matter = front_matter(&lines);
    let title_end = title_end(&lines, front_matter, title);
    let (head, rest) = lines.split_at(title_end.unwrap_or(front_matter));
    let mut out = head.concat();
    if !out.is_empty() {
        if !out.ends_with('\n') {
            out.push_str(line_end);
        }
        out.push_str(line_end);
    }
    if title_end.is_none() {
        out.push_str(&generated(&format!("# {}\n\n", title.trim())));
    }
    out.push_str(&generated(section));

    let (before, targets, after) = without_generated_sections(head, rest, section);
    for part in [before, &targets, after] {
        if !part.is_empty() {
            if !out.ends_with('\n') {
                out.push_str(line_end);
            }
            out.push_str(line_end);
            out.push_str(&part.concat());
        }
    }
    out
}

/// Whether the first section of `changelog` is an "Unreleased" section that this crate
/// wrote, so [`crate::prepend_release`] removes it. `title` is the configured title.
pub fn starts_with_unreleased(changelog: &str, title: &str) -> bool {
    let text = changelog.strip_prefix('\u{feff}').unwrap_or(changelog);
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let front_matter = front_matter(&lines);
    let start = title_end(&lines, front_matter, title).unwrap_or(front_matter);
    let rest = &lines[start..];
    first_section(rest).is_some_and(|first| is_generated_heading(rest[first]))
}

/// The position of the first line that starts a section.
fn first_section(lines: &[&str]) -> Option<usize> {
    let hidden = in_code_block_or_comment(lines);
    (0..lines.len()).find(|&i| !hidden[i] && is_section_start(lines[i]))
}

/// Whether `changelog` has a section of level 2 for `version`, with or without a `v`.
/// Text in a code block or a comment is not a section.
pub fn has_section(changelog: &str, version: &str) -> bool {
    let lines: Vec<&str> = changelog.lines().collect();
    let hidden = in_code_block_or_comment(&lines);
    lines
        .iter()
        .zip(hidden)
        .filter_map(|(line, is_hidden)| line.strip_prefix("## ").filter(|_| !is_hidden))
        .filter_map(|heading| heading.trim_start_matches('[').split([' ', ']']).next())
        .any(|name| without_v(name) == version)
}

/// The parts of `lines` before and after the generated "Unreleased" sections, if the
/// first section is one, and between them the targets of links in these sections that other
/// text needs, also `head`. Else, all lines are in the last part. The parts have no empty lines
/// where they meet other text.
fn without_generated_sections<'a, 'b>(
    head: &[&str],
    lines: &'a [&'b str],
    new: &str,
) -> (&'a [&'b str], Vec<&'b str>, &'a [&'b str]) {
    let (before, mut after) = lines.split_at(first_section(lines).unwrap_or(0));
    let mut is_removed = false;
    let mut targets = Vec::new();
    while let Some(length) = generated_section(after, new) {
        let section = after[..length].iter().copied();
        targets.extend(section.filter(|line| definition_label(line).is_some()));
        after = trim_start(&after[length..]);
        is_removed = true;
    }
    if is_removed {
        let before = trim_end(trim_start(before));
        let new: Vec<&str> = new.split_inclusive('\n').collect();
        let targets = needed(&targets, &[head, before, &new, after].concat());
        (before, targets, after)
    } else {
        (&[], Vec::new(), trim_start(lines))
    }
}

fn trim_start<'a, 'b>(lines: &'a [&'b str]) -> &'a [&'b str] {
    let text = lines.iter().position(|line| !is_blank(line));
    &lines[text.unwrap_or(lines.len())..]
}

fn trim_end<'a, 'b>(lines: &'a [&'b str]) -> &'a [&'b str] {
    let text = lines.iter().rposition(|line| !is_blank(line));
    &lines[..text.map_or(0, |last| last + 1)]
}

#[cfg(test)]
mod tests;
