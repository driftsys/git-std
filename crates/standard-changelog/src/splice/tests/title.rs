//! Which lines are the title and the front matter.

use super::*;

#[test]
fn the_title_can_follow_front_matter_and_comments() {
    for head in [
        "# Changes\n",
        "\n# Changes\n",
        "\u{feff}# Changes\n",
        "<!-- a comment -->\n\n# Changes\n",
        "<!--\n# Not a title\n-->\n# Changes\n",
        "---\n# a comment\nlayout: page\n---\n\n# Changes\n",
        "---\n## Settings of the page\n\n\"layout\": page\n---\n\n# Changes\n",
        "---\n---\n\n# Changes\n",
        "# Next.js Releases\n",
        "# Releases\n",
        "# Version history\n",
        "# Marching Cubes\n",
        "# Marketing 2025\n",
        "# JUnit 5 Release Notes\n",
        "# Release notes\n",
        "# 2025 Release Notes\n",
        "# [App](https://x/1.0) news\n",
        "---\n<<: *d\ntitle: x\n---\n\n# Changes\n",
        "---\n{\n  \"title\": \"x\"\n}\n---\n\n# Changes\n",
        "# V8 Release Notes\n",
        "# Version 2 Release Notes\n",
        "# v2ray: news\n",
        "# v2 (legacy API) release notes\n",
        "# Version history: all releases\n",
        "# Volume 2: Foo\n",
        "# May 2025 newsletter\n",
        "---\ntitle:\tChangelog\n---\n\n# Changes\n",
        "---\n  # a comment\n  title: Changelog\n---\n\n# Changes\n",
        "---\n## 1. Page settings\ntitle: Changelog\n---\n\n# Changes\n",
        "---\n## Upcoming\ntitle: Changelog\n---\n\n# Changes\n",
        "# 3D engine\n",
        "# Major 3 changes\n",
        "# 2025-12-01 changelog\n",
        "---\nog:image: x.png\n---\n\n# Changes\n",
        "---\n$schema: x\n---\n\n# Changes\n",
        "---\ntags:\n  - a\n---\n\n# Changes\n",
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
        "# 2025-12-01\n\n- a\n",
        "# 12 (2025-12-01)\n\n- a\n",
        "# Version 2\n\n- a\n",
        "# v2\n\n- a\n",
        "# December 1, 2025\n\n- a\n",
        "# Dec. 1, 2025\n\n- a\n",
        "# May 2025\n\n- a\n",
        "# Release 3\n\n- a\n",
        "# Release v2\n\n- a\n",
        "# Version 2: Foo\n\n- a\n",
        "# Release v2: Foo\n\n- a\n",
        "# v2 (beta)\n\n- a\n",
        "# Release 3: Foo (2025-12-01)\n\n- a\n",
        "# Version 2 (2025-12-01)\n\n- a\n",
        "# 1 December 2025\n\n- a\n",
        "# December 1st, 2025\n\n- a\n",
        "# Sept. 5, 2025\n\n- a\n",
        "# 2025-12-01 Winter release\n\n- a\n",
        "# [2025-12-01](https://x)\n\n- a\n",
        "# [Next]\n\n- a\n",
        "# [Next](https://x/changelog)\n\n- a\n",
        "# [App](https://x) 1.2.0\n\n- a\n",
        "# Release [App](https://x) v1.2.0 (2025-01-01)\n\n- a\n",
        "---\n\n## [App](https://x) 1.1.0\n\nNote: b\n\n---\n\n## 1.0.0\n\n- a\n",
        "---\n\n# 2025-12-01\n\nTwo fixes: a and b.\n\n---\n\n## 1.0.0\n\n- a\n",
        "---\n\n### Version 2\n\nTwo fixes: a and b.\n\n---\n\n## 1.0.0\n\n- a\n",
        "# 2025/12/01\n\n- a\n",
        "# Next\n\n- a\n",
        "# Next version\n\n- a\n",
        "# Upcoming\n\n- a\n",
        "# Next release\n\n- a\n",
        "About.\n\n# Title below text\n",
        "---\n\n## 1.1.0\n\n- b\n\n---\n\n## 1.0.0\n\n- a\n",
        "---\n\n## [Unreleased]\n\n- b\n\n---\n\n## 1.0.0\n\n- a\n",
        "---\n\n## Version 1.1\n\n- b\n\n---\n\n## 1.0.0\n\n- a\n",
        "---\n\n## 2025-12-01\n\n- b\n\n---\n\n## 1.0.0\n\n- a\n",
        "---\n\n### Version 1.1.0\n\n- b\n\n---\n\n## 1.0.0\n\n- a\n",
        "---\n\n**1.1.0**\n\n- fix: b\n\n---\n\n## 1.0.0\n\n- a\n",
        "---\n\n- a\n",
        "---\n\n## [Unreleased]\n\nNote: b\n\n---\n\n## 1.0.0\n\n- a\n",
        "---\n\n## Version 1.1\n\nNote: b\n\n---\n\n## 1.0.0\n\n- a\n",
        "---\n\n### 1.1.0\n\nNote: b\n\n---\n\n## 1.0.0\n\n- a\n",
        "---\n\nhttps://example.com\n\n---\n\n## 1.0.0\n\n- a\n",
        "---\n\n- fix: b\n\n---\n\n## 1.0.0\n\n- a\n",
        "---\n\n[a]: https://x\n\n---\n\n## 1.0.0\n\n- a\n",
        "---\n\n## 1.1.0\n\nNote: b\n\n---\n\n## 1.0.0\n\n- a\n",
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
fn front_matter_can_have_windows_line_ends() {
    let head = "---\r\nlayout: page\r\n---\r\n\r\n# Changes\r\n";
    assert_eq!(
        insert(&format!("{head}\r\n## 1.0.0\r\n\r\n- a\r\n")),
        format!(
            "{head}\r\n{}\r\n## 1.0.0\r\n\r\n- a\r\n",
            NEW.replace('\n', "\r\n")
        )
    );
}

/// Only a part of a paragraph of the user is equal to the configured title.
#[test]
fn a_paragraph_is_not_split_by_a_configured_title() {
    let title = "Changelog\n\nAll changes.";
    let text = "All changes.\nThe format is simple.\n";
    assert_eq!(
        splice(&format!("# Changelog\n\n{text}\n{OLD}"), NEW, title),
        format!("# Changelog\n\n{NEW}\n{text}\n{OLD}")
    );
}

#[test]
fn a_configured_title_can_have_blanks_at_the_line_ends() {
    let title = "Changelog  \nAll changes.";
    let first = splice("", NEW, title);
    assert_eq!(splice(&first, NEW, title), first);
}

#[test]
fn each_month_starts_the_heading_of_a_release() {
    for month in [
        "January",
        "Feb",
        "March",
        "Apr",
        "May",
        "Jun",
        "July",
        "Aug",
        "September",
        "Oct",
        "Nov.",
        "Dec",
    ] {
        let text = format!("# {month} 5, 2026\n\n- a\n");
        assert_eq!(insert(&text), format!("# Changelog\n\n{NEW}\n{text}"));
    }
}

#[test]
fn a_file_with_only_a_title_keeps_it() {
    for text in ["# Changes", "# Changes\n", "# Changes\n\n\n"] {
        assert_eq!(insert(text), format!("# Changes\n\n{NEW}"));
    }
}

#[test]
fn a_configured_title_can_have_more_than_one_line() {
    let title = "Changelog\n\nAll notable changes.";
    let once = splice(OLD, NEW, title);
    assert_eq!(once, format!("# {title}\n\n{NEW}\n{OLD}"));
    assert_eq!(splice(&once, NEW, title), once);
    let windows = once.replace('\n', "\r\n");
    assert_eq!(splice(&windows, NEW, title), windows);
    // A heading in the title is not a section, and a line break at the end is
    // not a part of the title.
    for (title, written) in [
        (
            "Changelog\n\n## About\n\nText.",
            "Changelog\n\n## About\n\nText.",
        ),
        ("Changelog\n", "Changelog"),
    ] {
        let expected = format!("# {written}\n\n{NEW}\n{OLD}");
        let once = splice(OLD, NEW, title);
        assert_eq!(once, expected);
        assert_eq!(splice(&once, NEW, title), expected);
    }
    // The file has fewer lines than the title.
    assert_eq!(
        splice("# Changelog\n", NEW, title),
        format!("# Changelog\n\n{NEW}")
    );
    // The user changed the text.
    let other = format!("# Changelog\n\nOther text.\n\n{OLD}");
    assert_eq!(
        splice(&other, NEW, title),
        format!("# Changelog\n\n{NEW}\nOther text.\n\n{OLD}")
    );
}

#[test]
fn the_configured_title_can_look_like_a_version() {
    for title in ["2.0 Changelog", "Unreleased and released"] {
        let once = splice(OLD, NEW, title);
        assert_eq!(once, format!("# {title}\n\n{NEW}\n{OLD}"));
        assert_eq!(splice(&once, NEW, title), once);
    }
}

#[test]
fn a_changelog_title_can_have_a_number() {
    for title in ["OAuth 2.0 library changelog", "Change Log for Python 3.12"] {
        let text = insert(&format!("# {title}\n\n{OLD}"));
        assert_eq!(text, format!("# {title}\n\n{NEW}\n{OLD}"));
    }
}
