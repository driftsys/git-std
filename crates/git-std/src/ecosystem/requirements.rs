//! Requirements on local crates in one Cargo manifest.

use std::ops::Range;

use semver::{Version, VersionReq};
use toml::Spanned;
use toml::de::{DeString, DeTable, DeValue};

/// A dependency with a `path`.
pub(super) struct PathDependency {
    name: String,
    pub(super) path: String,
    /// Whether a bump leaves the entry as it is, because of its form.
    is_fixed: bool,
    /// The `version`, and its position in the manifest with its quotes.
    requirement: Option<(String, Range<usize>)>,
}

/// Replace the requirements for which `version_of` gives a new version. Returns
/// the new content, and a message for each requirement that must be updated by hand.
pub(super) fn update_requirements(
    content: &str,
    version_of: impl Fn(&str) -> Option<String>,
) -> (String, Vec<String>) {
    let mut entries = path_dependencies(content);
    entries.extend(shared_dependencies(content));
    let mut entries: Vec<_> = entries
        .into_iter()
        .filter_map(|entry| Some((entry.name, entry.path, entry.requirement?, entry.is_fixed)))
        .collect();
    entries.sort_by_key(|(_, _, (_, span), _)| std::cmp::Reverse(span.start));
    let mut updated = content.to_string();
    let mut mismatches = Vec::new();
    for (name, path, (requirement, span), is_fixed) in entries {
        let Some(version) = version_of(&path) else {
            continue;
        };
        let replacement = replace_version(&requirement, &version);
        if let Some(replacement) = replacement.as_ref().filter(|_| is_fixed) {
            mismatches.push(format!(
                "[workspace.dependencies] {name}: version not updated \
                 — unsupported format (inline table required). \
                 Update manually: {name} = {{ version = \"{replacement}\", path = \"...\" }}"
            ));
        } else if let Some(replacement) = replacement {
            updated.replace_range(span, &format!("\"{replacement}\""));
        } else if !matches(&requirement, &version) {
            mismatches.push(mismatch(&name, &requirement, &version));
        }
    }
    mismatches.reverse();
    (updated, mismatches)
}

/// The requirement with `version` in place of its version, or `None` if it is
/// not a single version with an optional `=`, `^` or `~`.
pub(super) fn replace_version(requirement: &str, version: &str) -> Option<String> {
    let number = requirement.trim().trim_start_matches(['=', '^', '~']);
    let operator = &requirement.trim()[..requirement.trim().len() - number.len()];
    let is_number = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    let number = number.trim();
    if number.contains([',', ' ']) {
        return None;
    }
    let core = number.split(['-', '+']).next()?;
    (operator.len() <= 1 && core.split('.').all(is_number)).then(|| format!("{operator}{version}"))
}

fn mismatch(name: &str, requirement: &str, version: &str) -> String {
    format!("the requirement \"{requirement}\" for {name} does not match {version}")
}

fn matches(requirement: &str, version: &str) -> bool {
    match (VersionReq::parse(requirement), Version::parse(version)) {
        (Ok(requirement), Ok(version)) => requirement.matches(&version),
        _ => false,
    }
}

/// The entries with a `path` in the dependency tables of a crate.
pub(super) fn path_dependencies(content: &str) -> Vec<PathDependency> {
    const TABLES: [&str; 5] = [
        "dependencies",
        "dev-dependencies",
        "dev_dependencies",
        "build-dependencies",
        "build_dependencies",
    ];
    let Ok(document) = DeTable::parse(content) else {
        return Vec::new();
    };
    let document = document.get_ref();
    let mut parents = vec![document];
    if let Some(targets) = document.get("target").and_then(|t| t.get_ref().as_table()) {
        parents.extend(targets.values().filter_map(|t| t.get_ref().as_table()));
    }
    parents
        .into_iter()
        .flat_map(|parent| TABLES.iter().filter_map(|name| parent.get(*name)))
        .flat_map(|table| entries_with_path(table.get_ref()))
        .collect()
}

/// The entries of `[workspace.dependencies]`. Only an inline table on one line
/// is updated there.
pub(super) fn shared_dependencies(content: &str) -> Vec<PathDependency> {
    let Ok(document) = DeTable::parse(content) else {
        return Vec::new();
    };
    let workspace = document.get_ref().get("workspace");
    let Some(table) = workspace.and_then(|workspace| workspace.get_ref().get("dependencies"))
    else {
        return Vec::new();
    };
    let is_inline = |name: &str| {
        let entry = table.get_ref().get(name);
        let text = entry.and_then(|entry| content.get(entry.span()));
        text.is_some_and(|text| text.starts_with('{') && !text.contains('\n'))
    };
    let mut entries = entries_with_path(table.get_ref());
    for entry in &mut entries {
        entry.is_fixed = !is_inline(&entry.name);
    }
    entries
}

fn entries_with_path(table: &DeValue<'_>) -> Vec<PathDependency> {
    let entry_with_path = |(name, entry): (&Spanned<DeString<'_>>, &Spanned<DeValue<'_>>)| {
        let field = |key: &str| entry.get_ref().get(key);
        let path = field("path")?.get_ref().as_str()?.to_string();
        let requirement = field("version")
            .and_then(|version| Some((version.get_ref().as_str()?.to_string(), version.span())));
        Some(PathDependency {
            name: name.get_ref().to_string(),
            path,
            is_fixed: false,
            requirement,
        })
    };
    let entries = table.as_table().into_iter().flatten();
    entries.filter_map(entry_with_path).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_single_version_is_replaced() {
        for (requirement, expected) in [
            ("1.0.0", "2.0.0"),
            ("1", "2.0.0"),
            ("=1.0.0", "=2.0.0"),
            ("^1.0", "^2.0.0"),
            ("~ 1.0.0", "~2.0.0"),
            ("1.0.0-rc.1", "2.0.0"),
            ("1.0.0+build-1", "2.0.0"),
        ] {
            let replaced = replace_version(requirement, "2.0.0");
            assert_eq!(replaced.as_deref(), Some(expected), "{requirement}");
        }
    }

    #[test]
    fn any_other_requirement_is_kept() {
        for requirement in [
            ">=1.0.0",
            ">=1, <3",
            "1.0.0-rc.1, <3",
            "=1.0.0+b, <3",
            "1.*",
            "*",
            "",
        ] {
            assert_eq!(replace_version(requirement, "2.0.0"), None, "{requirement}");
        }
    }
}
