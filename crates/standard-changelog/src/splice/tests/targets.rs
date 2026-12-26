//! The targets of links in a generated section that is removed.

use super::{NEW, OLD, PLAIN, assert_replaced, insert};

const NOTES: &str =
    "### BREAKING CHANGES\n\n- See the [guide], [PROJ-1], [abc1234]\n  and [#12].\n";

fn removed(targets: &str) -> String {
    format!("{PLAIN}\n{NOTES}\n{targets}")
}

#[test]
fn a_target_stays_if_text_below_uses_it() {
    for (link, target) in [
        ("[guide]", "[guide]: https://x\n"),
        ("[Guide]", "[guide]: https://x\n"),
        ("[text][guide]", "[guide]: https://x\n"),
        ("[#12]", "[#12]: https://x/12\n"),
        ("[PROJ-1]", "[PROJ-1]: https://x/1\n"),
        ("[abc1234]", "[abc1234]: https://x/c\n"),
    ] {
        let old = format!("{OLD}- See {link}.\n");
        assert_eq!(
            insert(&format!("# Changelog\n\n{}\n{old}", removed(target))),
            format!("# Changelog\n\n{NEW}\n{target}\n{old}")
        );
        // The release has the target itself.
        assert_replaced(&removed(target), &format!("{old}\n{target}"));
    }
}

#[test]
fn a_target_with_spaces_stays_if_the_link_has_a_line_break() {
    let section = PLAIN.replace("- a\n", "- a [Keep a Changelog]\n");
    let target = "[Keep a Changelog]: https://x\n";
    let old = format!("{OLD}- See [Keep a\n  Changelog].\n");
    assert_eq!(
        insert(&format!("# Changelog\n\n{section}\n{target}\n{old}")),
        format!("# Changelog\n\n{NEW}\n{target}\n{old}")
    );
}

#[test]
fn a_target_stays_if_the_introduction_uses_it() {
    let target = "[guide]: https://x\n";
    assert_eq!(
        insert(&format!(
            "# Changelog\n\nSee the [guide].\n\n{}\n{OLD}",
            removed(target)
        )),
        format!("# Changelog\n\n{NEW}\nSee the [guide].\n\n{target}\n{OLD}")
    );
}

#[test]
fn a_target_that_the_introduction_defines_is_removed() {
    let introduction = "See the [guide].\n\n[guide]: https://x\n";
    assert_eq!(
        insert(&format!(
            "# Changelog\n\n{introduction}\n{}\n{OLD}",
            removed("[guide]: https://x\n")
        )),
        format!("# Changelog\n\n{NEW}\n{introduction}\n{OLD}")
    );
}

#[test]
fn a_target_stays_if_the_title_uses_it() {
    let target = "[guide]: https://x\n";
    assert_eq!(
        insert(&format!(
            "# [guide] Changelog\n\n{}\n{OLD}",
            removed(target)
        )),
        format!("# [guide] Changelog\n\n{NEW}\n{target}\n{OLD}")
    );
}

#[test]
fn a_target_stays_if_the_new_section_uses_it() {
    let target = "[guide]: https://x\n";
    let new = format!("{NEW}\n{NOTES}");
    let text = format!("# Changelog\n\n{new}\n{target}\n{OLD}");
    assert_eq!(super::splice(&text, &new, "Changelog"), text);
}

/// Text in parentheses with a space is not the target of the link before it.
#[test]
fn a_target_stays_if_a_link_before_parentheses_uses_it() {
    let target = "[guide]: https://x\n";
    let old = format!("{OLD}- See the [guide](now with examples).\n");
    assert_eq!(
        insert(&format!("# Changelog\n\n{}\n{old}", removed(target))),
        format!("# Changelog\n\n{NEW}\n{target}\n{old}")
    );
}

/// git-std writes this for `accept #12(second part)`.
#[test]
fn a_reference_before_parentheses_does_not_end_the_section() {
    let section = PLAIN.replace("- a\n", "- a [#12](second part)\n");
    assert_replaced(&format!("{section}\n[#12]: https://x/12\n"), OLD);
}

#[test]
fn a_target_that_stays_does_not_keep_other_generated_text() {
    let targets = "[guide]: https://x\n[PROJ-1]: https://x/1\n[#12]: https://x/12\n";
    let old = format!("{OLD}- See [PROJ-1].\n");
    let sections = format!("{}\n{}", removed(targets), removed(targets));
    assert_eq!(
        insert(&format!("# Changelog\n\n{sections}\n{old}")),
        format!("# Changelog\n\n{NEW}\n[PROJ-1]: https://x/1\n\n{old}")
    );
}

#[test]
fn a_target_in_the_last_line_of_the_file_stays() {
    let text = format!(
        "# Changelog\n\nSee the [guide].\n\n{}",
        removed("[guide]: https://x")
    );
    assert_eq!(
        insert(&text),
        format!("# Changelog\n\n{NEW}\nSee the [guide].\n\n[guide]: https://x")
    );
}

/// The time must grow with the size of the file only. If each target reads the whole
/// file, this needs minutes.
#[test]
fn many_targets_need_little_time() {
    const COUNT: usize = 20_000;
    let entries: String = (0..COUNT)
        .map(|i| format!("- a ([abc1234]), closes [P-{i}]\n"))
        .collect();
    let targets: String = (0..COUNT)
        .map(|i| format!("[P-{i}]: https://x/{i}\n"))
        .collect();
    // The release has the targets itself.
    let old = format!("{OLD}{entries}\n{targets}");
    let section = PLAIN.replace("- a\n  (abc1234)\n", &entries);
    let text = format!("# Changelog\n\n{section}\n{targets}\n{old}");
    let start = std::time::Instant::now();
    let text = super::splice(&text, NEW, "Changelog");
    let time = start.elapsed();
    assert!(text == format!("# Changelog\n\n{NEW}\n{old}"));
    // The computer can be busy, so the limit is high.
    assert!(time.as_secs() < 60, "{time:?}");
}
