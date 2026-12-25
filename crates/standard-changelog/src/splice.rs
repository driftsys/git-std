//! Insert a rendered section into an existing changelog.

use crate::hidden::in_code_block_or_comment;
use crate::link::without_v;
use crate::title::{front_matter, title_end};
use crate::unreleased::{generated_section, is_blank, is_section_start};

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

    let (before, after) = without_generated_sections(rest, section);
    for part in [before, after] {
        if !part.is_empty() {
            out.push_str(line_end);
            out.push_str(&part.concat());
        }
    }
    out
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

/// The lines before and after the generated "Unreleased" sections, if the first
/// section is one. Else, all lines are in the second part. The parts have no
/// empty lines where they meet other text.
fn without_generated_sections<'a, 'b>(
    lines: &'a [&'b str],
    new: &str,
) -> (&'a [&'b str], &'a [&'b str]) {
    let hidden = in_code_block_or_comment(lines);
    let first = (0..lines.len()).find(|&i| !hidden[i] && is_section_start(lines[i]));
    let (before, mut after) = lines.split_at(first.unwrap_or(0));
    let mut is_removed = false;
    while let Some(length) = generated_section(after, new) {
        after = trim_start(&after[length..]);
        is_removed = true;
    }
    if is_removed {
        (trim_end(trim_start(before)), after)
    } else {
        (&[], trim_start(lines))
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
