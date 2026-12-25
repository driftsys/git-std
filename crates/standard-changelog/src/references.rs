//! Reference-only prefixes of conventional commit footer values.

/// Extract a leading list of references, stopping before prose or a blank line.
pub(crate) fn extract_references(value: &str) -> Vec<String> {
    let mut references = Vec::new();
    for line in value.lines() {
        if line.trim().is_empty() {
            break;
        }
        for token in line
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|s| !s.is_empty())
        {
            let token = if is_url(token) {
                token
            } else {
                token.trim_end_matches(['.', ';'])
            };
            if digits(token) {
                references.push(format!("#{token}"));
            } else if token.strip_prefix('#').is_some_and(digits)
                || is_qualified_reference(token)
                || is_tracker_reference(token)
                || is_url(token)
            {
                references.push(token.to_string());
            } else {
                return references;
            }
        }
    }
    references
}

/// Keep one `(token, reference)` pair for each reference, at the position of the
/// first one. If the commit also closes the issue, the pair has the first token
/// that closes it, and not `refs`.
pub(crate) fn without_repeats(refs: Vec<(String, String)>) -> Vec<(String, String)> {
    let mut kept: Vec<(String, String)> = Vec::new();
    for (token, value) in refs {
        match kept.iter_mut().find(|(_, other)| *other == value) {
            Some((kept_token, _)) if kept_token == "refs" => *kept_token = token,
            Some(_) => {}
            None => kept.push((token, value)),
        }
    }
    kept
}

fn digits(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit())
}

/// Whether the entire value names an issue in another repository.
pub(crate) fn is_qualified_reference(value: &str) -> bool {
    let Some((repository, number)) = value.rsplit_once('#') else {
        return false;
    };
    repository.contains('/')
        && digits(number)
        && repository.split('/').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        })
}

fn is_tracker_reference(value: &str) -> bool {
    let Some((project, number)) = value.rsplit_once('-') else {
        return false;
    };
    project.starts_with(|c: char| c.is_ascii_alphabetic())
        && project
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
        && digits(number)
}

fn is_url(value: &str) -> bool {
    value
        .strip_prefix("https://")
        .or_else(|| value.strip_prefix("http://"))
        .is_some_and(|rest| !rest.is_empty() && !rest.starts_with('/'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ChangelogConfig, build_release};

    fn refs_of(message: &str) -> Vec<(String, String)> {
        let config = ChangelogConfig::default();
        let release = build_release(&[("abc1234", message)], "1.0.0", None, &config).unwrap();
        release.groups[0].1[0].refs.clone()
    }

    fn pairs(refs: &[(&str, &str)]) -> Vec<(String, String)> {
        refs.iter()
            .map(|(token, value)| (token.to_string(), value.to_string()))
            .collect()
    }

    #[test]
    fn repeated_reference_is_listed_once_in_the_order_of_the_first() {
        assert_eq!(
            refs_of("feat: add auth\n\nRefs: #2\nRefs: #1, #2\nRefs: #2"),
            pairs(&[("refs", "#2"), ("refs", "#1")])
        );
    }

    #[test]
    fn issue_that_is_closed_and_referenced_is_listed_as_closed() {
        for message in [
            "feat: add auth\n\nRefs: #1\nRefs: #2\nCloses: #1",
            "feat: add auth\n\nCloses: #1\nRefs: #1\nRefs: #2",
        ] {
            let expected = pairs(&[("closes", "#1"), ("refs", "#2")]);
            assert_eq!(refs_of(message), expected, "{message}");
        }
    }

    #[test]
    fn issue_closed_with_two_words_is_listed_under_the_first() {
        assert_eq!(
            refs_of("fix: repair auth\n\nFixes: #1\nCloses: #1"),
            pairs(&[("fixes", "#1")])
        );
    }

    #[test]
    fn url_targets_keep_their_path_punctuation() {
        assert_eq!(
            extract_references("https://tracker.test/ticket/12; #78"),
            ["https://tracker.test/ticket/12;", "#78"]
        );
        assert_eq!(
            extract_references("https://tracker.test/ticket/12."),
            ["https://tracker.test/ticket/12."]
        );
    }

    #[test]
    fn punctuation_and_invalid_references_have_explicit_boundaries() {
        assert_eq!(
            extract_references("#12, #34.\nPROJ-56;"),
            ["#12", "#34", "PROJ-56"]
        );
        for invalid in [
            "#",
            "#12abc",
            "99problems",
            "owner//#12",
            "PROJ-",
            "https://",
            "café#1",
        ] {
            assert!(extract_references(invalid).is_empty(), "{invalid}");
        }
    }
}
