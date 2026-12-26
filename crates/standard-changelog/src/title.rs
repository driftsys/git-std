//! Find the front matter and the title of a changelog.

use crate::hidden::comment;
use crate::unreleased::{is_blank, is_version_heading};

/// The number of lines of the front matter, or 0.
pub(crate) fn front_matter(lines: &[&str]) -> usize {
    let is_fence = |line: &&str| line.trim_end() == "---";
    if !lines.first().is_some_and(is_fence) {
        return 0;
    }
    let Some(length) = lines.iter().skip(1).position(is_fence) else {
        return 0;
    };
    // With a release or text between them, the two lines are horizontal rules.
    let between = &lines[1..=length];
    // `#` also starts a comment of YAML, which has no empty line below it.
    let has_release = between.iter().enumerate().any(|(i, line)| {
        is_version_heading(line)
            || ["# ", "## ", "### "]
                .iter()
                .any(|start| line.starts_with(start))
                && names_a_release(line)
                && between.get(i + 1).is_some_and(|next| is_blank(next))
    });
    let first = between
        .iter()
        .find(|line| !is_blank(line) && !line.trim_start().starts_with('#'));
    if has_release || first.is_some_and(|line| !is_yaml_key(line)) {
        0
    } else {
        length + 2
    }
}

/// Whether `line` starts with a key of YAML, as in `layout: page`, and not with a
/// mark of Markdown.
fn is_yaml_key(line: &str) -> bool {
    let line = line.trim();
    let has_key = line.ends_with(':') || line.contains(": ") || line.contains(":\t");
    let is_markdown = line.starts_with(['-', '*', '+', '>', '[', '|', '`', '<']);
    // `<<` merges another mapping, and `{` starts one in the style of JSON.
    has_key && !is_markdown || line.starts_with("<<:") || line.starts_with('{')
}

/// The number of lines up to the title and with it. Only comments and empty lines
/// can come before the title, after the front matter. The heading of a release is a
/// title only if it is the configured `title`.
pub(crate) fn title_end(lines: &[&str], front_matter: usize, title: &str) -> Option<usize> {
    let mut position = front_matter;
    loop {
        let line = lines.get(position)?;
        if let Some(text) = line.strip_prefix("# ") {
            // The configured title can have more than one line.
            let mut configured = title.trim().lines();
            if configured
                .next()
                .is_some_and(|first| first.trim_end() == text.trim())
            {
                let others = configured.clone().count();
                let next = &lines[position + 1..];
                // The last line can be a part of a longer paragraph of the user.
                let has_end = next
                    .get(others)
                    .is_none_or(|line| is_blank(line) || line.starts_with('#'));
                let has_others = has_end
                    && next.len() >= others
                    && configured.zip(next).all(|(a, b)| a.trim() == b.trim());
                return Some(position + 1 + if has_others { others } else { 0 });
            }
            return (!names_a_release(line)).then_some(position + 1);
        }
        position += if is_blank(line) {
            1
        } else {
            comment(&lines[position..])?
        };
    }
}

/// Whether the heading `line` is the one of a release: it has a version, as in
/// `# Version 1.0`, is a number or a date, also with a name after the number of a
/// version, as in `# Version 2: Name`, or starts with a date such as `2025-12-01`
/// or with a word such as "Unreleased".
/// A heading with the word "changelog", as in `# Changelog for Python 3.12`, is one
/// only if it starts with a version.
pub(crate) fn names_a_release(line: &str) -> bool {
    let name = without_link_targets(line).to_lowercase();
    if !is_version_heading(line) && (name.contains("changelog") || name.contains("change log")) {
        return false;
    }
    let text = name.trim_start_matches(['#', ' ', '[']).trim_end();
    let has_version = text
        .as_bytes()
        .windows(3)
        .any(|part| part[0].is_ascii_digit() && part[1] == b'.' && part[2].is_ascii_digit());
    let is_next = text.trim_end_matches(']') == "next"
        || ["unreleased", "upcoming", "next release", "next version"]
            .iter()
            .any(|start| text.starts_with(start));
    has_version || is_next || is_number_or_date(text)
}

/// `line` without the targets of its links: `[App](https://x) 1.0` is `[App] 1.0`.
fn without_link_targets(line: &str) -> String {
    let mut parts = line.split("](");
    let mut text = parts.next().unwrap_or_default().to_string();
    for part in parts {
        text.push(']');
        text.push_str(part.split_once(')').map_or("", |(_, after)| after));
    }
    text
}

/// Whether the lowercase `text` is a number, as in `version 2`, or a date, as in
/// `december 1, 2025`, or starts with a date such as `2025-12-01`. A name can follow
/// the number of a version, as in `version 2: foo` or `v2 (beta)`. A number before other
/// words, as in `2025 release notes`, is a part of a title.
fn is_number_or_date(text: &str) -> bool {
    const MONTHS: [&str; 12] = [
        "january",
        "february",
        "march",
        "april",
        "may",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
    ];
    let is_month = |word: &str| {
        word == "sept"
            || MONTHS
                .iter()
                .any(|month| word == *month || word == &month[..3])
    };
    let is_number = |word: &str| {
        let digits = ["st", "nd", "rd", "th"]
            .iter()
            .find_map(|end| word.strip_suffix(end))
            .unwrap_or(word);
        digits.starts_with(|c: char| c.is_ascii_digit())
            && digits
                .chars()
                .all(|c| c.is_ascii_digit() || "-/.".contains(c))
    };
    let after_word = ["version ", "release "]
        .iter()
        .find_map(|start| text.strip_prefix(start));
    let version = after_word.or_else(|| text.strip_prefix('v'));
    let has_name = version.is_some_and(|text| {
        let text = text.strip_prefix('v').unwrap_or(text);
        let name = text.trim_start_matches(|c: char| c.is_ascii_digit());
        name.len() < text.len()
            && (name.starts_with(':') || name.trim_start().starts_with('(') && name.ends_with(')'))
    });
    let text = after_word.unwrap_or(text);
    let words: Vec<&str> = text
        .strip_prefix('v')
        .unwrap_or(text)
        .split_whitespace()
        .map(|word| word.trim_matches(|c| "()[].,:-".contains(c)))
        .filter(|word| !word.is_empty())
        .collect();
    let starts_with_date = words
        .first()
        .is_some_and(|word| is_number(word) && word.matches(['-', '/']).count() == 2);
    has_name
        || starts_with_date
        || words.iter().any(|word| is_number(word))
            && words.iter().all(|word| is_number(word) || is_month(word))
}
