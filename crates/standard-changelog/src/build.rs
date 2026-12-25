use crate::{ChangelogConfig, ChangelogEntry, VersionRelease};

/// Build a [`VersionRelease`] from raw commit data.
///
/// Each entry in `commits` is a `(short_hash, full_message)` pair. Messages
/// are parsed with [`standard_commit::parse`]; non-conventional messages are
/// silently skipped. Commits whose type appears in [`ChangelogConfig::hidden`]
/// get no entry, and neither do commits whose type is missing from
/// [`ChangelogConfig::sections`]. A breaking commit of either kind still
/// contributes its breaking change notes.
///
/// Returns `None` when no visible groups or breaking changes are produced.
///
/// # Example
///
/// ```
/// use standard_changelog::{build_release, ChangelogConfig};
///
/// let commits = vec![
///     ("abc1234", "feat: add login"),
///     ("def5678", "fix: handle timeout"),
///     ("ghi9012", "chore: update deps"),  // hidden by default
/// ];
///
/// let config = ChangelogConfig::default();
/// let release = build_release(&commits, "1.0.0", None, &config).unwrap();
/// assert_eq!(release.groups.len(), 2); // Features + Bug Fixes
/// ```
pub fn build_release(
    commits: &[(&str, &str)],
    version: &str,
    prev_tag: Option<&str>,
    config: &ChangelogConfig,
) -> Option<VersionRelease> {
    let release = assemble_release(commits, version, prev_tag, config);
    if release.groups.is_empty() && release.breaking_changes.is_empty() {
        None
    } else {
        Some(release)
    }
}

/// Build a [`VersionRelease`] for a tagged release, even when nothing is
/// visible.
///
/// Works like [`build_release`], but always returns a release. When every
/// commit is hidden or non-conventional, `groups` and `breaking_changes` are
/// empty. [`render_version`](crate::render_version) renders such a release as
/// a maintenance line.
///
/// # Example
///
/// ```
/// use standard_changelog::{build_tagged_release, ChangelogConfig};
///
/// let commits = vec![("abc1234", "chore(deps): update x")];
/// let config = ChangelogConfig::default();
/// let release = build_tagged_release(&commits, "1.0.1", Some("v1.0.0"), &config);
/// assert!(release.groups.is_empty());
/// assert_eq!(release.prev_tag.as_deref(), Some("1.0.0"));
/// ```
pub fn build_tagged_release(
    commits: &[(&str, &str)],
    version: &str,
    prev_tag: Option<&str>,
    config: &ChangelogConfig,
) -> VersionRelease {
    assemble_release(commits, version, prev_tag, config)
}

fn assemble_release(
    commits: &[(&str, &str)],
    version: &str,
    prev_tag: Option<&str>,
    config: &ChangelogConfig,
) -> VersionRelease {
    use std::collections::{HashMap, HashSet};

    let section_map: HashMap<&str, &str> = config
        .sections
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();

    let hidden_set: HashSet<&str> = config.hidden.iter().map(|s| s.as_str()).collect();

    let mut groups_map: HashMap<String, Vec<ChangelogEntry>> = HashMap::new();
    let mut breaking_changes = Vec::new();
    let mut seen_breaking_changes = HashSet::new();

    for (short_hash, message) in commits {
        let parsed = match standard_commit::parse(message) {
            Ok(c) => c,
            Err(_) => continue,
        };

        let section_title = section_map
            .get(parsed.r#type.as_str())
            .filter(|_| !hidden_set.contains(parsed.r#type.as_str()));
        let Some(section_title) = section_title else {
            // A commit without an entry (hidden type, or a type missing from
            // the sections) still passes its breaking information to the
            // release notes.
            if parsed.is_breaking {
                let notes: Vec<&str> = parsed
                    .footers
                    .iter()
                    .filter(|f| matches!(f.token.as_str(), "BREAKING CHANGE" | "BREAKING-CHANGE"))
                    .map(|f| f.value.as_str())
                    .collect();
                let notes = if notes.is_empty() {
                    vec![parsed.description.as_str()]
                } else {
                    notes
                };
                for note in notes {
                    if seen_breaking_changes.insert(note.to_string()) {
                        breaking_changes.push(note.to_string());
                    }
                }
            }
            continue;
        };
        let section_title = (*section_title).to_string();

        let mut refs = Vec::new();
        for footer in &parsed.footers {
            match footer.token.as_str() {
                "BREAKING CHANGE" | "BREAKING-CHANGE" => {
                    if seen_breaking_changes.insert(footer.value.clone()) {
                        breaking_changes.push(footer.value.clone());
                    }
                }
                "Refs" | "Closes" | "Fixes" | "Resolves" => {
                    let token = footer.token.to_lowercase();
                    refs.extend(
                        crate::references::extract_references(&footer.value)
                            .into_iter()
                            .map(|value| (token.clone(), value)),
                    );
                }
                _ => {}
            }
        }

        let entry = ChangelogEntry {
            scope: parsed.scope,
            description: parsed.description,
            hash: (*short_hash).to_string(),
            is_breaking: parsed.is_breaking,
            refs: crate::references::without_repeats(refs),
        };

        groups_map.entry(section_title).or_default().push(entry);
    }

    // Order groups by section config order.
    let groups: Vec<(String, Vec<ChangelogEntry>)> = config
        .sections
        .iter()
        .filter_map(|(_, title)| groups_map.remove_entry(title))
        .collect();

    VersionRelease {
        tag: version.to_string(),
        date: String::new(),
        prev_tag: prev_tag.map(|t| t.strip_prefix('v').unwrap_or(t).to_string()),
        groups,
        breaking_changes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_tagged_release_returns_empty_release_when_all_hidden() {
        let config = ChangelogConfig::default();
        let commits = vec![("abc1234", "chore(deps): update x\n")];
        let release = build_tagged_release(&commits, "1.0.1", Some("v1.0.0"), &config);
        assert_eq!(release.tag, "1.0.1");
        assert!(release.groups.is_empty());
        assert!(release.breaking_changes.is_empty());
        assert_eq!(release.prev_tag, Some("1.0.0".to_string()));
    }

    #[test]
    fn build_tagged_release_matches_build_release_when_visible() {
        let config = ChangelogConfig::default();
        let commits = vec![("abc1234", "feat: add feature\n")];
        let tagged = build_tagged_release(&commits, "1.0.0", None, &config);
        let plain = build_release(&commits, "1.0.0", None, &config).unwrap();
        assert_eq!(
            format!("{:?}", tagged.groups),
            format!("{:?}", plain.groups)
        );
        assert_eq!(tagged.breaking_changes, plain.breaking_changes);
    }

    #[test]
    fn hidden_breaking_commit_with_footer_keeps_breaking_note() {
        let config = ChangelogConfig::default();
        let commits = vec![(
            "abc1234",
            "build!: drop support for Rust 1.70\n\nBREAKING CHANGE: MSRV is now 1.80",
        )];
        let release = build_tagged_release(&commits, "2.0.0", Some("v1.0.0"), &config);
        assert_eq!(release.breaking_changes, vec!["MSRV is now 1.80"]);
        assert!(release.groups.is_empty());
        let rendered = crate::render_version(&release, &config, &crate::RepoHost::Unknown);
        assert!(!rendered.contains("Maintenance release"), "got: {rendered}");
        assert!(build_release(&commits, "2.0.0", None, &config).is_some());
    }

    #[test]
    fn hidden_breaking_commit_without_footer_uses_description() {
        let config = ChangelogConfig::default();
        let commits = vec![("abc1234", "chore!: drop node 18\n")];
        let release = build_tagged_release(&commits, "2.0.0", None, &config);
        assert_eq!(release.breaking_changes, vec!["drop node 18"]);
        assert!(release.groups.is_empty());
    }

    #[test]
    fn build_release_basic() {
        let config = ChangelogConfig::default();
        let commits = vec![
            ("abc1234", "feat: add feature\n"),
            ("def5678", "fix: fix bug\n"),
        ];
        let release = build_release(&commits, "1.0.0", None, &config).unwrap();
        assert_eq!(release.tag, "1.0.0");
        assert_eq!(release.groups.len(), 2);
    }

    #[test]
    fn groups_follow_the_order_of_the_configured_sections() {
        let sections = [
            ("perf", "Speed"),
            ("fix", "Changes"),
            ("docs", "Texts"),
            ("feat", "News"),
            ("refactor", "Changes"),
            ("revert", "Undone"),
        ];
        let config = ChangelogConfig {
            sections: sections.map(|(k, v)| (k.into(), v.into())).to_vec(),
            ..ChangelogConfig::default()
        };
        let commits = sections.map(|(kind, _)| format!("{kind}: change {kind}"));
        let commits: Vec<_> = commits.iter().rev().map(|m| ("abc", m.as_str())).collect();
        let release = build_release(&commits, "1.0.0", None, &config).unwrap();
        let groups: Vec<_> = release
            .groups
            .iter()
            .map(|(title, entries)| {
                let texts: Vec<_> = entries.iter().map(|e| e.description.as_str()).collect();
                (title.as_str(), texts.join(", "))
            })
            .collect();
        // The entries of a section keep the order of the commits.
        let expected = [
            ("Speed", "change perf"),
            ("Changes", "change refactor, change fix"),
            ("Texts", "change docs"),
            ("News", "change feat"),
            ("Undone", "change revert"),
        ];
        assert_eq!(
            groups,
            expected.map(|(title, text)| (title, text.to_string()))
        );
    }

    #[test]
    fn build_release_skips_hidden() {
        let config = ChangelogConfig::default();
        let commits = vec![("abc1234", "chore: cleanup\n")];
        assert!(build_release(&commits, "1.0.0", None, &config).is_none());
    }

    #[test]
    fn build_release_extracts_breaking_changes() {
        let config = ChangelogConfig::default();
        let commits = vec![(
            "abc1234",
            "feat: new api\n\nBREAKING CHANGE: removed old endpoints",
        )];
        let release = build_release(&commits, "2.0.0", Some("v1.0.0"), &config).unwrap();
        assert_eq!(release.breaking_changes, vec!["removed old endpoints"]);
        assert_eq!(release.prev_tag, Some("1.0.0".to_string()));
    }

    #[test]
    fn build_release_extracts_refs() {
        let config = ChangelogConfig::default();
        let commits = vec![("abc1234", "feat: add auth\n\nCloses: #45, #46\nRefs: 99")];
        let release = build_release(&commits, "1.0.0", None, &config).unwrap();
        let entries = &release.groups[0].1;
        assert_eq!(entries[0].refs.len(), 3);
        assert_eq!(
            entries[0].refs[0],
            ("closes".to_string(), "#45".to_string())
        );
        assert_eq!(
            entries[0].refs[1],
            ("closes".to_string(), "#46".to_string())
        );
        assert_eq!(entries[0].refs[2], ("refs".to_string(), "#99".to_string()));
    }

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
            let mut refs = refs_of(message);
            refs.sort();
            assert_eq!(
                refs,
                pairs(&[("closes", "#1"), ("refs", "#2")]),
                "{message}"
            );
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
    fn build_release_skips_non_conventional() {
        let config = ChangelogConfig::default();
        let commits = vec![
            ("abc1234", "not a conventional commit"),
            ("def5678", "feat: valid one\n"),
        ];
        let release = build_release(&commits, "1.0.0", None, &config).unwrap();
        assert_eq!(release.groups.len(), 1);
        assert_eq!(release.groups[0].1.len(), 1);
    }

    #[test]
    fn build_release_none_when_empty() {
        let config = ChangelogConfig::default();
        let commits: Vec<(&str, &str)> = vec![];
        assert!(build_release(&commits, "1.0.0", None, &config).is_none());
    }
}

#[cfg(test)]
mod squash_tests {
    use super::*;

    #[test]
    fn reference_lists_stop_before_body_prose() {
        let message = "feat: feature\n\nRefs: #45, #46 99\nowner/repo#1177 PROJ-123 https://tracker.test/issue/4\n\nPasted body #777";
        let release = build_release(
            &[("abc", message)],
            "1.0.0",
            None,
            &ChangelogConfig::default(),
        )
        .unwrap();
        let refs: Vec<_> = release.groups[0].1[0]
            .refs
            .iter()
            .map(|(_, value)| value.as_str())
            .collect();
        assert_eq!(
            refs,
            [
                "#45",
                "#46",
                "#99",
                "owner/repo#1177",
                "PROJ-123",
                "https://tracker.test/issue/4"
            ]
        );
    }

    #[test]
    fn reference_extraction_does_not_resume_after_prose() {
        for value in ["#12 followed by #34", "#12\nprose #34", "#12\n\n#34"] {
            let message = format!("fix: feature\n\nRefs: {value}");
            let release = build_release(
                &[("abc", &message)],
                "1.0.0",
                None,
                &ChangelogConfig::default(),
            )
            .unwrap();
            assert_eq!(
                release.groups[0].1[0].refs,
                vec![("refs".into(), "#12".into())]
            );
        }
    }

    #[test]
    fn exact_breaking_notes_are_unique_in_first_occurrence_order() {
        let messages = [
            "feat!: first\n\nBREAKING CHANGE: Multi-line note.\n\nSecond paragraph.",
            "fix!: second\n\nBREAKING-CHANGE: Hyphenated note.\n\nSecond paragraph.",
            "fix!: third\n\nBREAKING CHANGE: multi-line note.\n\nSecond paragraph.",
            "fix!: fourth\n\nBREAKING CHANGE: Multi-line note!\n\nSecond paragraph.",
            "fix!: fifth\n\nBREAKING CHANGE: Multi-line  note.\n\nSecond paragraph.",
            "fix!: sixth\n\nBREAKING-CHANGE: Multi-line note.\n\nSecond paragraph.",
            "fix!: seventh\n\nBREAKING-CHANGE: Hyphenated note.\n\nSecond paragraph.",
        ];
        let commits: Vec<_> = messages.iter().map(|message| ("abc", *message)).collect();
        let config = ChangelogConfig::default();
        let release = build_release(&commits, "1.0.0", None, &config).unwrap();
        assert_eq!(
            release.breaking_changes,
            [
                "Multi-line note.\n\nSecond paragraph.",
                "Hyphenated note.\n\nSecond paragraph.",
                "multi-line note.\n\nSecond paragraph.",
                "Multi-line note!\n\nSecond paragraph.",
                "Multi-line  note.\n\nSecond paragraph.",
            ]
        );
        let other = build_release(&commits[..1], "2.0.0", Some("1.0.0"), &config).unwrap();
        assert_eq!(other.breaking_changes.len(), 1);
    }

    #[test]
    fn breaking_commit_with_type_missing_from_sections_keeps_breaking_note() {
        let config = ChangelogConfig::default();
        let commits = vec![(
            "abc1234",
            "custom!: drop X\n\nBREAKING CHANGE: X is removed",
        )];
        let release = build_tagged_release(&commits, "2.0.0", Some("v1.0.0"), &config);
        assert_eq!(release.breaking_changes, vec!["X is removed"]);
        assert!(release.groups.is_empty());
        let rendered = crate::render_version(&release, &config, &crate::RepoHost::Unknown);
        assert!(!rendered.contains("Maintenance release"), "got: {rendered}");
        assert!(rendered.contains("X is removed"), "got: {rendered}");
    }

    #[test]
    fn breaking_commit_with_unlisted_type_and_no_footer_uses_description() {
        let config = ChangelogConfig::default();
        let commits = vec![("abc1234", "custom!: drop X\n")];
        let release = build_tagged_release(&commits, "2.0.0", None, &config);
        assert_eq!(release.breaking_changes, vec!["drop X"]);
    }

    #[test]
    fn hidden_type_listed_in_sections_gets_no_entry() {
        let mut config = ChangelogConfig::default();
        config
            .sections
            .push(("chore".to_string(), "Chores".to_string()));
        assert!(config.hidden.iter().any(|t| t == "chore"));
        let commits = vec![("abc1234", "chore: tidy\n")];
        let release = build_tagged_release(&commits, "1.0.1", None, &config);
        assert!(release.groups.is_empty());
    }

    #[test]
    fn hidden_type_listed_in_sections_keeps_breaking_note() {
        let mut config = ChangelogConfig::default();
        config
            .sections
            .push(("chore".to_string(), "Chores".to_string()));
        let commits = vec![("abc1234", "chore!: drop X\n")];
        let release = build_tagged_release(&commits, "2.0.0", None, &config);
        assert_eq!(release.breaking_changes, vec!["drop X"]);
        assert!(release.groups.is_empty());
    }
}
