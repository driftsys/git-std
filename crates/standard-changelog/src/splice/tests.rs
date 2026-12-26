use super::*;

mod targets;
mod title;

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
fn all_generated_sections_at_the_top_are_replaced() {
    assert_replaced(PLAIN, OLD);
    assert_replaced(LINKED, OLD);
    assert_replaced(&format!("{LINKED}\n{PLAIN}\n\n{LINKED}"), OLD);
    let empty = "## Unreleased (2026-01-01)\n\nMaintenance release with no user-facing changes.\n";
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
fn a_release_with_a_smaller_heading_stays() {
    // Older versions wrote the notes without indentation.
    let note = "### BREAKING CHANGES\n\n- first\n\nsecond\n";
    let new = format!("{NEW}\n### BREAKING CHANGES\n\n- first\n\n  second\n");
    let release = "### 1.0.1\n\n- b ([abc1234])\n\n[abc1234]: https://y\n";
    let text = format!("# Changelog\n\n{PLAIN}\n{note}\n{release}");
    assert_eq!(
        splice(&text, &new, "Changelog"),
        format!("# Changelog\n\n{new}\n{release}")
    );
    assert_replaced(PLAIN, release);
}

#[test]
fn an_entry_without_a_hash_stays() {
    let text = insert(&format!("# Changelog\n\n{PLAIN}- my entry\n\n{OLD}"));
    assert_eq!(text, format!("# Changelog\n\n{NEW}\n- my entry\n\n{OLD}"));
}

/// The commit of the note can be gone, so the new section can have no notes.
#[test]
fn a_list_of_breaking_changes_is_replaced() {
    let notes = "### BREAKING CHANGES\n\n- x\n";
    assert_replaced(&format!("{PLAIN}\n{notes}"), OLD);
    let linked = LINKED.replace("[Unreleased]: ", &format!("{notes}\n[Unreleased]: "));
    assert_replaced(&linked, OLD);
    assert_replaced(&format!("## Unreleased (2026-01-01)\n\n{notes}"), OLD);
    let paragraphs = "### BREAKING CHANGES\n\n- x\n\n  second\n- y\n";
    assert_replaced(&format!("{PLAIN}\n{paragraphs}"), OLD);
}

/// Without its first entries and its heading, the list would be a part of the
/// group above it.
#[test]
fn a_list_with_empty_lines_between_its_entries_stays_whole() {
    for list in ["- x\n\n- y\n", "- x\n\n  second\n\n- y\n"] {
        assert_replaced(PLAIN, &format!("### BREAKING CHANGES\n\n{list}\n{OLD}"));
    }
}

/// The new section has no note, so nothing separates the entries from the release.
#[test]
fn a_release_with_a_heading_of_level_3_stays() {
    let notes = "### BREAKING CHANGES\n\n- x\n";
    for heading in [
        "### 2025-12-01",
        "### v2",
        "### Unreleased",
        "### [App](https://x) 1.0.1",
    ] {
        let release = format!("{heading}\n\n- old (def5678)\n");
        assert_replaced(&format!("{PLAIN}\n{notes}"), &release);
        assert_replaced(PLAIN, &release);
    }
}

/// The next run would take the group for a part of the generated section above it.
#[test]
fn breaking_changes_above_another_group_stay() {
    let rest = "### BREAKING CHANGES\n\n- x\n\n### Winter fixes\n\n- z (abc9999)\n";
    assert_replaced(PLAIN, &format!("{rest}\n{OLD}"));
}

/// The entries of git-std have these targets, so all of them are removed.
#[test]
fn a_generated_target_is_removed_if_other_text_uses_it() {
    let rest = "## [Unreleased]\n\n- by hand\n";
    assert_replaced(LINKED, rest);
    assert_replaced(&format!("{LINKED}\n{PLAIN}"), &format!("{rest}\n{OLD}"));
}

#[test]
fn a_group_can_have_a_name_like_a_release() {
    let new = NEW.replace("Features", "Upcoming removals");
    let old = PLAIN.replace("Features", "Upcoming removals");
    assert_eq!(
        splice(&format!("# Changelog\n\n{old}\n{OLD}"), &new, "Changelog"),
        format!("# Changelog\n\n{new}\n{OLD}")
    );
}

#[test]
fn the_target_of_a_link_stays_if_other_text_uses_it() {
    let notes = "### BREAKING CHANGES\n\n- See the [guide].\n";
    let target = "[guide]: https://x\n";
    let removed = format!("{PLAIN}\n{notes}");
    let old = "## 1.0.0 (2026-01-01)\n\n- See the [guide].\n";
    assert_replaced(&removed, &format!("{target}\n{old}"));
    // The release has the target itself.
    assert_replaced(&format!("{removed}\n{target}"), &format!("{old}\n{target}"));
    assert_replaced(&format!("{removed}\n{target}"), OLD);
}

#[test]
fn other_text_about_breaking_changes_stays() {
    for text in [
        "### Upgrade notes\n\n- x\n",
        "### BREAKING CHANGES\n\nText.\n",
        "### BREAKING CHANGES\n",
    ] {
        assert_replaced(PLAIN, &format!("{text}\n{OLD}"));
    }
}

/// Version 0.12.2 could write the text of a signature in place of the date.
#[test]
fn a_section_without_a_date_stays() {
    let old = PLAIN.replace("2026-01-01", "Good \"git\"");
    assert!(old.starts_with("## Unreleased (Good \"git\")\n"));
    let text = insert(&format!("# Changelog\n\n{old}\n{OLD}"));
    assert_eq!(text, format!("# Changelog\n\n{NEW}\n{old}\n{OLD}"));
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
