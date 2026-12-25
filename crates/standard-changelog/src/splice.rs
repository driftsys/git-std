//! Insert a rendered section into an existing changelog.

use crate::hidden::{comment, in_code_block_or_comment};
use crate::unreleased::{
    generated_section, is_blank, is_section_start, is_version_heading, names_a_release,
};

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
        out.push_str(&generated(&format!("# {title}\n\n")));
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

/// The number of lines of the front matter, or 0.
fn front_matter(lines: &[&str]) -> usize {
    let is_fence = |line: &&str| line.trim_end() == "---";
    if !lines.first().is_some_and(is_fence) {
        return 0;
    }
    let Some(length) = lines.iter().skip(1).position(is_fence) else {
        return 0;
    };
    // With a release between them, the two lines are horizontal rules.
    let has_release = lines[1..=length]
        .iter()
        .any(|line| is_version_heading(line) || line.starts_with("## ") && names_a_release(line));
    if has_release { 0 } else { length + 2 }
}

/// The number of lines up to the title and with it. Only comments and empty lines
/// can come before the title, after the front matter. The heading of a release is a
/// title only if it is the configured `title`.
fn title_end(lines: &[&str], front_matter: usize, title: &str) -> Option<usize> {
    let mut position = front_matter;
    loop {
        let line = lines.get(position)?;
        if let Some(text) = line.strip_prefix("# ") {
            let is_title = text.trim() == title.trim() || !names_a_release(line);
            return is_title.then_some(position + 1);
        }
        position += if is_blank(line) {
            1
        } else {
            comment(&lines[position..])?
        };
    }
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
mod tests {
    use super::*;

    const NEW: &str = "## Unreleased (2026-01-02)\n\n### Features\n\n- new (abc1234)\n";
    const OLD: &str = "## 1.0.0 (2026-01-01)\n\n- old\n";
    const PLAIN: &str = "## Unreleased (2026-01-01)\n\n### Features\n\n- a\n  (abc1234)\n";
    const LINKED: &str = "## [Unreleased] (2026-01-01)\n\n### Features\n\n- a ([abc1234])\n\n\
        [Unreleased]: https://x\n[abc1234]: https://y\n";

    /// Insert `NEW` two times, and check that the second time changes nothing.
    fn insert(existing: &str) -> String {
        let once = splice(existing, NEW, "Changelog");
        assert_eq!(splice(&once, NEW, "Changelog"), once, "second run");
        once
    }

    /// Check that `rest` stays below the new section if `removed` is there now.
    fn assert_replaced(removed: &str, rest: &str) {
        assert_eq!(
            insert(&format!("# Changelog\n\n{removed}\n{rest}")),
            format!("# Changelog\n\n{NEW}\n{rest}")
        );
    }

    #[test]
    fn the_section_goes_below_the_title() {
        for rest in [
            "All notable changes.\n\n### [9.3.2](https://x) (2021-01-01)\n\n## [9.3.0] (2020-01-01)\n",
            "### 1.0.1\n\n* a\n\n# [1.0.0](https://x)\n\n* b\n",
            "<a name=\"1.8.2\"></a>\n# 1.8.2 meteoric-mining\n\n## Bug Fixes\n",
            "#### v1.1.0\n\n- a\n",
            "5.0.0 / 2024-09-10\n==================\n\n * a\n",
            "<!--\n## 1.2.3 (YYYY-MM-DD)\n-->\n\n## 1.0.0\n",
            "<details>\n\n## 1.0.0\n\n</details>\n",
            "```x``` is a tool.\n\n## 1.0.0\n",
            "- a list\n\n## 1.0.0\n",
        ] {
            assert_eq!(
                insert(&format!("# Changelog\n\n{rest}")),
                format!("# Changelog\n\n{NEW}\n{rest}")
            );
        }
    }

    #[test]
    fn the_title_can_follow_front_matter_and_comments() {
        for head in [
            "# Changes\n",
            "\n# Changes\n",
            "\u{feff}# Changes\n",
            "<!-- a comment -->\n\n# Changes\n",
            "<!--\n# Not a title\n-->\n# Changes\n",
            "---\n# a comment\nlayout: page\n---\n\n# Changes\n",
        ] {
            assert_eq!(
                insert(&format!("{head}{OLD}")),
                format!("{head}\n{NEW}\n{OLD}")
            );
        }
    }

    #[test]
    fn a_file_without_a_title_gets_one() {
        assert_eq!(insert(""), format!("# Changelog\n\n{NEW}"));
        for text in [
            OLD,
            "# [1.2.0](https://x) (2026-01-01)\n\n- a\n",
            "# v1.2.0\n\n- a\n",
            "# Version 0.8.21\n\n- a\n",
            "# Release 0.1.46 (2024-02-07)\n\n- a\n",
            "# [Unreleased]\n\n- a\n",
            "# 1.2.0 (changelog)\n\n- a\n",
            "About.\n\n# Title below text\n",
            "---\n\n## 1.1.0\n\n- b\n\n---\n\n## 1.0.0\n\n- a\n",
            "---\n\n## [Unreleased]\n\n- b\n\n---\n\n## 1.0.0\n\n- a\n",
            "---\n\n## Version 1.1\n\n- b\n\n---\n\n## 1.0.0\n\n- a\n",
            "<!-- not closed\n# Title\n",
        ] {
            assert_eq!(insert(text), format!("# Changelog\n\n{NEW}\n{text}"));
        }
        assert_eq!(
            insert(&format!("---\nlayout: page\n---\n\n{OLD}")),
            format!("---\nlayout: page\n---\n\n# Changelog\n\n{NEW}\n{OLD}")
        );
    }

    #[test]
    fn a_file_with_only_a_title_keeps_it() {
        for text in ["# Changes", "# Changes\n", "# Changes\n\n\n"] {
            assert_eq!(insert(text), format!("# Changes\n\n{NEW}"));
        }
    }

    #[test]
    fn all_generated_sections_at_the_top_are_replaced() {
        assert_replaced(PLAIN, OLD);
        assert_replaced(LINKED, OLD);
        assert_replaced(&format!("{LINKED}\n{PLAIN}\n\n{LINKED}"), OLD);
        let empty =
            "## Unreleased (2026-01-01)\n\nMaintenance release with no user-facing changes.\n";
        assert_replaced(empty, OLD);
        assert_replaced(&PLAIN.replacen(")\n", ")  \n", 1), OLD);
        // A formatter can change the list markers.
        assert_replaced(&PLAIN.replace("- ", "* "), OLD);
        assert_replaced(&LINKED.replace("- ", "+ "), OLD);
        // Without an empty line before the release.
        assert_eq!(
            insert(&format!("# Changelog\n{PLAIN}{OLD}")),
            format!("# Changelog\n\n{NEW}\n{OLD}")
        );
    }

    #[test]
    fn text_below_a_generated_section_stays() {
        for rest in [
            "All notable changes.\n\n### 1.0.2\n\n- b\n\n## 1.0.0\n",
            "- a list of the user\n\n## 1.0.0\n",
            "  indented text\n\n## 1.0.0\n",
            "See [Keep a Changelog].\n\n[Keep a Changelog]: https://x\n\n## 1.0.0\n",
            "# Old title\n\nAbout.\n\n## 1.0.0\n",
            "### 1.0.1\n\n- b\n",
            "```\n## 1.0.0\n```\n",
            "[semver]: https://semver.org\n\nWe follow [semver].\n\n## 1.0.0\n",
            "[//]: # (A comment)\n\n## 1.0.0\n",
            "### Version 1.2\n\n- b (added)\n- c\n\n### 2024-03-01\n\n- d\n",
            "### How to read this file\n\nText.\n\n## 1.0.0\n",
            "### Notes\n",
        ] {
            assert_replaced(PLAIN, rest);
            assert_replaced(LINKED, rest);
            let note = "### BREAKING CHANGES\n\n- first\n\n  second\n- other\n";
            if !rest.starts_with("  ") {
                let new = format!("{NEW}\n{note}");
                assert_eq!(
                    splice(
                        &format!("# Changelog\n\n{PLAIN}\n{note}\n{rest}"),
                        &new,
                        "Changelog"
                    ),
                    format!("# Changelog\n\n{new}\n{rest}")
                );
            }
        }
    }

    /// Older versions wrapped a line before a long first word.
    #[test]
    fn an_entry_with_an_empty_first_line_is_replaced() {
        let word = "x".repeat(100);
        let section = PLAIN.replace("- a\n", &format!("- b (abc1235)\n-\n  {word}\n"));
        assert_replaced(&section, OLD);
    }

    #[test]
    fn a_byte_order_mark_stays_at_the_start() {
        assert_eq!(
            insert(&format!("\u{feff}{OLD}")),
            format!("\u{feff}# Changelog\n\n{NEW}\n{OLD}")
        );
    }

    #[test]
    fn a_generated_section_below_an_introduction_is_replaced() {
        for intro in [
            "All changes.",
            "```\n## Unreleased (2026-01-01)\n```",
            "````\n```\n## Unreleased (2026-01-01)\n````",
            "<!--\n## Unreleased (2026-01-01)\n-->",
        ] {
            for section in [PLAIN, LINKED] {
                assert_eq!(
                    insert(&format!("# Changelog\n\n{intro}\n\n{section}\n{OLD}")),
                    format!("# Changelog\n\n{NEW}\n{intro}\n\n{OLD}")
                );
            }
        }
    }

    #[test]
    fn the_configured_title_can_look_like_a_version() {
        for title in ["2.0 Changelog", "Unreleased and released"] {
            let once = splice(OLD, NEW, title);
            assert_eq!(once, format!("# {title}\n\n{NEW}\n{OLD}"));
            assert_eq!(splice(&once, NEW, title), once);
        }
    }

    /// Older versions wrote the notes without indentation.
    #[test]
    fn a_note_without_indentation_is_replaced() {
        let note = "- first\nline\n\nsecond:\n\n### Migration\n\n```sh\n# install\nx\n```\n\n\
            [note]: https://z\nthird\n- other\n";
        let indented = note.replace('\n', "\n  ").replace("\n  \n", "\n\n");
        let indented = indented.trim_end().replace("\n  - other", "\n- other");
        let new = format!("{NEW}\n### BREAKING CHANGES\n\n{indented}\n");
        let links = "\n[Unreleased]: https://x\n[abc1234]: https://y\n";
        let linked = PLAIN
            .replace("## Unreleased", "## [Unreleased]")
            .replace("(abc1234)", "([abc1234])");
        for old in [
            format!("{PLAIN}\n### BREAKING CHANGES\n\n{note}"),
            format!("{linked}\n### BREAKING CHANGES\n\n{note}{links}"),
        ] {
            assert_eq!(
                splice(&format!("# Changelog\n\n{old}\n{OLD}"), &new, "Changelog"),
                format!("# Changelog\n\n{new}\n{OLD}")
            );
            // Other text is not a part of the note.
            let text = "Text of the user.\n";
            assert_eq!(
                splice(
                    &format!("# Changelog\n\n{old}\n{text}\n{OLD}"),
                    &new,
                    "Changelog"
                ),
                format!("# Changelog\n\n{new}\n{text}\n{OLD}")
            );
        }
    }

    #[test]
    fn a_changelog_title_can_have_a_number() {
        for title in ["OAuth 2.0 library changelog", "Change Log for Python 3.12"] {
            let text = insert(&format!("# {title}\n\n{OLD}"));
            assert_eq!(text, format!("# {title}\n\n{NEW}\n{OLD}"));
        }
    }

    #[test]
    fn an_entry_without_a_hash_stays() {
        let text = insert(&format!("# Changelog\n\n{PLAIN}- my entry\n\n{OLD}"));
        assert_eq!(text, format!("# Changelog\n\n{NEW}\n- my entry\n\n{OLD}"));
    }

    #[test]
    fn notes_stay_if_the_new_section_has_none() {
        let notes = "### BREAKING CHANGES\n\n- move the file by hand\n";
        let text = insert(&format!("# Changelog\n\n{PLAIN}\n{notes}\n{OLD}"));
        assert_eq!(text, format!("# Changelog\n\n{NEW}\n{notes}\n{OLD}"));
    }

    #[test]
    fn a_code_block_like_the_one_of_a_note_stays() {
        let block = "```sh\nmy command\n```\n";
        let note = "### BREAKING CHANGES\n\n- first\n\n  ```sh\n  x\n  ```\n";
        let links = "\n[Unreleased]: https://x\n[abc1234]: https://y\n";
        let linked = PLAIN
            .replace("## Unreleased", "## [Unreleased]")
            .replace("(abc1234)", "([abc1234])");
        for new in [
            format!("{PLAIN}\n{note}"),
            format!("{linked}\n{note}{links}"),
        ] {
            let once = splice(&format!("# Changelog\n\n{block}\n{OLD}"), &new, "Changelog");
            assert_eq!(once, format!("# Changelog\n\n{new}\n{block}\n{OLD}"));
            assert_eq!(splice(&once, &new, "Changelog"), once);
        }
        // The old note had no code block. No note is below the links.
        let old = format!("{linked}\n### BREAKING CHANGES\n\n- first\n{links}");
        let new = format!("{linked}\n{note}{links}");
        assert_eq!(
            splice(
                &format!("# Changelog\n\n{old}\n{block}\n{OLD}"),
                &new,
                "Changelog"
            ),
            format!("# Changelog\n\n{new}\n{block}\n{OLD}")
        );
    }

    /// Prettier separates all entries if one has more than one paragraph.
    #[test]
    fn separated_notes_are_replaced() {
        let note = "### BREAKING CHANGES\n\n- first\n\n  second\n- other\n";
        let new = format!("{NEW}\n{note}");
        let old = note.replace("\n- other", "\n\n- other");
        let text = "- a list of the user\n";
        assert_eq!(
            splice(
                &format!("# Changelog\n\n{PLAIN}\n{old}\n{text}\n{OLD}"),
                &new,
                "Changelog"
            ),
            format!("# Changelog\n\n{new}\n{text}\n{OLD}")
        );
    }

    #[test]
    fn nothing_of_a_release_is_removed() {
        // The code block of the note has no end.
        let release = "## 1.0.0\n\n```\nx\n```\n\n[abc1234]: https://y\n";
        let note = "### BREAKING CHANGES\n\n- first\n\n```\nx\n";
        let text = insert(&format!("# Changelog\n\n{PLAIN}\n{note}\n{release}"));
        assert!(text.ends_with(release), "{text}");

        // A note that has the line of a heading does not reach that heading.
        let note = "### BREAKING CHANGES\n\n- first\n";
        let new = format!("{NEW}\n{note}\n  ## 1.0.0\n");
        let text = splice(&format!("{PLAIN}\n{note}\n{release}"), &new, "Changelog");
        // Not the indented line of the new note.
        assert!(text.ends_with(&format!("\n{release}")), "{text}");
    }

    #[test]
    fn other_unreleased_sections_stay() {
        for heading in [
            "## [Unreleased]",
            "## Unreleased",
            "## Unreleased ideas",
            "## Unreleased (soon)",
            "## Unreleased (next-month)",
            "## Unreleased (2026)",
            "## Unreleased (2026-01-011)",
            "## Unreleased (2026-01-01) draft",
        ] {
            let rest = format!("{heading}\n\n- by hand\n\n{OLD}");
            assert_eq!(
                insert(&format!("# Changelog\n\n{rest}")),
                format!("# Changelog\n\n{NEW}\n{rest}")
            );
        }
        for rest in [format!("{OLD}\n{PLAIN}"), format!("### 1.0.1\n\n{PLAIN}")] {
            assert_eq!(
                insert(&format!("# Changelog\n\n{rest}")),
                format!("# Changelog\n\n{NEW}\n{rest}")
            );
        }
    }

    #[test]
    fn line_ends_stay() {
        let crlf = |text: &str| text.replace('\n', "\r\n");
        let text = crlf(&format!("# Changelog\n\n{LINKED}\nAbout.\n\n{OLD}"));
        assert_eq!(
            insert(&text),
            crlf(&format!("# Changelog\n\n{NEW}\nAbout.\n\n{OLD}"))
        );
        // The first line decides.
        assert_eq!(
            insert(&format!("# Changelog\n\n{}", crlf(OLD))),
            format!("# Changelog\n\n{NEW}\n{}", crlf(OLD))
        );
    }
}
