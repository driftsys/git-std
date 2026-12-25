//! Lines of a Markdown text that a code block or an HTML comment hides.

/// For each line, whether it is part of a code block. A code block without an end
/// hides nothing. Fences must be at the start of the line.
pub(crate) fn in_code_block(lines: &[&str]) -> Vec<bool> {
    hidden(lines, code_block)
}

/// For each line, whether it is part of a code block or starts in a comment.
pub(crate) fn in_code_block_or_comment(lines: &[&str]) -> Vec<bool> {
    hidden(lines, |lines| {
        code_block(lines).or_else(|| Some(1..comment(lines)?))
    })
}

/// The number of lines of the HTML comment that starts with the first line.
pub(crate) fn comment(lines: &[&str]) -> Option<usize> {
    let first = lines.first()?.strip_prefix("<!--")?;
    if first.contains("-->") {
        return Some(1);
    }
    let end = lines.iter().skip(1).position(|line| line.contains("-->"))?;
    Some(end + 2)
}

/// `block` gives the hidden lines of a block that starts with the first line.
fn hidden(lines: &[&str], block: impl Fn(&[&str]) -> Option<std::ops::Range<usize>>) -> Vec<bool> {
    let mut hidden = vec![false; lines.len()];
    let mut start = 0;
    while start < lines.len() {
        match block(&lines[start..]) {
            Some(range) => {
                let end = start + range.end;
                hidden[start + range.start..end].fill(true);
                start = end;
            }
            None => start += 1,
        }
    }
    hidden
}

fn code_block(lines: &[&str]) -> Option<std::ops::Range<usize>> {
    let (character, length, info) = fence(lines.first()?)?;
    // This is inline code.
    if character == '`' && info.contains('`') {
        return None;
    }
    let end = lines.iter().skip(1).position(|line| {
        fence(line).is_some_and(|(other, other_length, info)| {
            other == character && other_length >= length && info.trim().is_empty()
        })
    })?;
    Some(0..end + 2)
}

/// The character and the length of the fence, and the text after it.
fn fence(line: &str) -> Option<(char, usize, &str)> {
    let character = line.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let info = line.trim_start_matches(character);
    let length = line.len() - info.len();
    (length >= 3).then_some((character, length, info))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn visible(text: &str) -> String {
        let lines: Vec<&str> = text.split(' ').collect();
        let hidden = in_code_block_or_comment(&lines);
        let visible = lines.iter().zip(hidden).filter(|(_, hidden)| !hidden);
        visible.map(|(line, _)| *line).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn closed_blocks_hide_lines() {
        for (text, expected) in [
            ("a ``` b ``` c", "a c"),
            ("a ```sh b ```sh c ``` d", "a d"),
            ("a ```` b ``` c ````` d", "a d"),
            ("a ~~~ b ``` c ~~~ d", "a d"),
            ("a ``` b c", "a ``` b c"),
            ("```x``` a ``` b", "```x``` a ``` b"),
            ("a <!-- b --> c", "a <!-- c"),
            ("<!--a--> b --> c", "<!--a--> b --> c"),
            ("<!-- a b", "<!-- a b"),
            ("<!-- ``` a --> b ``` c", "<!-- b ``` c"),
        ] {
            assert_eq!(visible(text), expected, "{text}");
        }
    }
}
