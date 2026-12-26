//! Link definitions such as `[label]: https://x`, and the links that use them.

use std::collections::HashSet;

/// The label of the link definition `line`.
pub(crate) fn definition_label(line: &str) -> Option<&str> {
    Some(line.strip_prefix('[')?.split_once("]: ")?.0)
}

/// `label` in the form in which Markdown compares labels: without a difference
/// between upper and lower case, or between a space and a line break.
pub(crate) fn normalized(label: &str) -> String {
    let words: Vec<&str> = label.split_whitespace().collect();
    words.join(" ").to_lowercase()
}

/// The normalized labels in square brackets in `text`. This includes the text of a link
/// with its own target, such as `[label](https://x)`: `[label](some words)` is not one.
pub(crate) fn labels(text: &str) -> impl Iterator<Item = String> + '_ {
    let mut start = None;
    text.char_indices().filter_map(move |(i, c)| {
        match c {
            '[' => start = Some(i + 1),
            ']' => {
                return Some(normalized(&text[start.take()?..i]));
            }
            _ => {}
        }
        None
    })
}

/// The definitions in `removed` that the text `remaining` needs: it uses their label
/// and does not define it.
///
/// The label `Unreleased` never counts. It is the one of a heading, and its target
/// compares with a release that the new section replaces.
pub(crate) fn needed<'a>(removed: &[&'a str], remaining: &[&str]) -> Vec<&'a str> {
    if removed.is_empty() {
        return Vec::new();
    }
    let used: HashSet<String> = labels(&remaining.concat()).collect();
    let mut defined: HashSet<String> = remaining
        .iter()
        .filter_map(|line| definition_label(line.trim_start()).map(normalized))
        .collect();
    let needed = removed.iter().filter(|line| {
        definition_label(line).map(normalized).is_some_and(|label| {
            label != "unreleased" && used.contains(&label) && defined.insert(label)
        })
    });
    needed.copied().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_are_the_innermost_brackets() {
        for (text, expected) in [
            (
                "a ([abc1234]), closes [#1], [P-2]",
                &["abc1234", "#1", "p-2"][..],
            ),
            ("[Keep a\n  Changelog]", &["keep a changelog"]),
            ("[text][label] [label][]", &["text", "label", "label", ""]),
            ("[a [b] c]", &["b"]),
            ("[a](https://x) b] [c", &["a"]),
        ] {
            assert_eq!(labels(text).collect::<Vec<_>>(), expected, "{text}");
        }
    }
}
