//! Insert a rendered section into an existing changelog.

/// Insert `section` before the first `## ` heading of `existing` that is not in a
/// code block, in place of the generated "Unreleased" sections there. All other
/// text stays as it is. If no `# ` heading comes before, the file gets `title`.
pub(crate) fn splice(existing: &str, section: &str, title: &str) -> String {
    let has_crlf = existing
        .split_inclusive('\n')
        .next()
        .is_some_and(|line| line.ends_with("\r\n"));
    let generated = |text: &str| {
        if has_crlf {
            text.replace('\n', "\r\n")
        } else {
            text.to_string()
        }
    };

    let (preamble, mut rest) = existing.split_at(first_section(existing));
    while let Some(after) = strip_generated_unreleased(rest) {
        rest = after;
    }

    let mut out = String::new();
    if !preamble.lines().any(|line| line.starts_with("# ")) {
        out.push_str(&generated(&format!("# {title}\n\n")));
    }
    if !preamble.trim().is_empty() {
        out.push_str(preamble);
        if !preamble.ends_with('\n') {
            out.push_str(&generated("\n"));
        }
        if !preamble
            .lines()
            .next_back()
            .unwrap_or_default()
            .trim()
            .is_empty()
        {
            out.push_str(&generated("\n"));
        }
    }
    out.push_str(&generated(section));
    if !rest.is_empty() {
        out.push_str(&generated("\n"));
        out.push_str(rest);
    }
    out
}

/// The position of the first `## ` heading outside a code block, or the length
/// of `text`. A code block without an end does not hide a heading.
fn first_section(text: &str) -> usize {
    let mut position = 0;
    let mut code_block = None;
    let mut hidden = None;
    for line in text.split_inclusive('\n') {
        match (code_block, fence(line)) {
            (None, Some(start)) if start.can_open => code_block = Some(start),
            (Some(start), Some(end)) if end.closes(start) => {
                code_block = None;
                hidden = None;
            }
            _ if !line.starts_with("## ") => {}
            (None, _) => return position,
            (Some(_), _) => hidden = hidden.or(Some(position)),
        }
        position += line.len();
    }
    hidden.unwrap_or(position)
}

/// A line that can start or end a code block.
#[derive(Clone, Copy)]
struct Fence {
    character: char,
    length: usize,
    /// Text after backticks must not contain a backtick, as in inline code.
    can_open: bool,
    /// Only white space follows.
    can_close: bool,
}

impl Fence {
    fn closes(self, start: Self) -> bool {
        self.can_close && self.character == start.character && self.length >= start.length
    }
}

fn fence(line: &str) -> Option<Fence> {
    let character = line.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let after = line.trim_start_matches(character);
    let length = line.len() - after.len();
    (length >= 3).then(|| Fence {
        character,
        length,
        can_open: character == '~' || !after.contains('`'),
        can_close: after.trim().is_empty(),
    })
}

/// The text after the generated "Unreleased" section at the start of `text`.
///
/// The section ends before the next line that starts with `# ` or `## `.
fn strip_generated_unreleased(text: &str) -> Option<&str> {
    let mut lines = text.split_inclusive('\n');
    let heading = lines.next().filter(|line| is_generated_unreleased(line))?;
    let length: usize = lines
        .take_while(|line| !line.starts_with("# ") && !line.starts_with("## "))
        .map(str::len)
        .sum();
    Some(&text[heading.len() + length..])
}

/// Whether `line` is the heading that [`crate::render_version`] writes for
/// unreleased changes: with a date, and in brackets if it is a link.
///
/// A heading without a date is written by hand, as in "Keep a Changelog". A
/// section with such a date that a user wrote cannot be told apart.
fn is_generated_unreleased(line: &str) -> bool {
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

    const NEW: &str = "## 1.1.0 (2026-01-02)\n\n- new\n";
    const OLD: &str = "## 1.0.0 (2026-01-01)\n\n- old\n";

    #[test]
    fn replaces_all_generated_sections_at_the_top() {
        let plain = "## Unreleased (2026-01-01)\n\n- a\n\n";
        let linked = "## [Unreleased] (2026-01-01)\n\n- a\n\n[Unreleased]: https://x\n\n";
        let existing = format!("# Changelog\n\n{linked}{plain}{linked}{OLD}");
        assert_eq!(
            splice(&existing, NEW, "Changelog"),
            format!("# Changelog\n\n{NEW}\n{OLD}")
        );
    }

    #[test]
    fn keeps_a_section_written_by_hand() {
        for heading in [
            "## [Unreleased]",
            "## Unreleased",
            "## Unreleased ideas",
            "## Unreleased (soon)",
            "## Unreleased (2026-01-01) draft",
        ] {
            let existing = format!("# Changelog\n\n{heading}\n\n- by hand\n\n{OLD}");
            let text = splice(&existing, NEW, "Changelog");
            assert!(
                text.contains(&format!("{heading}\n\n- by hand\n\n{OLD}")),
                "{heading}: {text}"
            );
        }
    }

    #[test]
    fn keeps_a_second_title_and_its_introduction() {
        let rest = format!("# Old title\n\nAbout.\n\n{OLD}");
        let existing = format!("# Changelog\n\n## Unreleased (2026-01-01)\n\n- a\n\n{rest}");
        assert_eq!(
            splice(&existing, NEW, "Changelog"),
            format!("# Changelog\n\n{NEW}\n{rest}")
        );
    }

    #[test]
    fn keeps_a_generated_section_below_a_release() {
        let existing = format!("# Changelog\n\n{OLD}\n## Unreleased (2026-01-01)\n\n- a\n");
        assert_eq!(
            splice(&existing, NEW, "Changelog"),
            format!(
                "# Changelog\n\n{NEW}\n{existing}",
                existing = &existing[13..]
            )
        );
    }

    #[test]
    fn a_heading_in_a_code_block_is_not_a_section() {
        let intro = "# Changelog\n\n```\n## Unreleased (2026-01-01)\n```\n\n";
        assert_eq!(
            splice(&format!("{intro}{OLD}"), NEW, "Changelog"),
            format!("{intro}{NEW}\n{OLD}")
        );
    }

    #[test]
    fn only_a_closed_code_block_hides_a_heading() {
        for intro in [
            "```x``` is a tool.\n\n",
            "```\nnot closed\n\n",
            "````\n```\n## Unreleased (2026-01-01)\n````\n\n",
            "~~~\n```\n## Unreleased (2026-01-01)\n~~~\n\n",
        ] {
            let existing = format!("# Changelog\n\n{intro}{OLD}");
            let once = splice(&existing, NEW, "Changelog");
            assert_eq!(once, format!("# Changelog\n\n{intro}{NEW}\n{OLD}"));
        }
    }

    #[test]
    fn a_title_below_other_text_is_the_title() {
        for before in ["<!-- a comment -->\n\n", "---\nlayout: page\n---\n"] {
            let intro = format!("{before}# Changes\n\n");
            assert_eq!(
                splice(&format!("{intro}{OLD}"), NEW, "Changelog"),
                format!("{intro}{NEW}\n{OLD}")
            );
        }
    }

    #[test]
    fn adds_a_title_to_a_file_without_one() {
        assert_eq!(splice("", NEW, "News"), format!("# News\n\n{NEW}"));
        assert_eq!(splice(OLD, NEW, "News"), format!("# News\n\n{NEW}\n{OLD}"));
    }
}
