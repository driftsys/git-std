use std::path::Path;

use super::{ConfigRow, Hint, configuration};
use crate::config::{self, ScopesConfig};

// ── Configuration section ─────────────────────────────────────────────────────

pub(super) fn build_config_section(root: &Path) -> (Vec<ConfigRow>, Vec<Hint>) {
    let mut hints = Vec::new();

    // Bootstrap health checks: .git-blame-ignore-revs and blame.ignoreRevsFile.
    let ignore_revs = root.join(".git-blame-ignore-revs");
    if !ignore_revs.exists() {
        hints.push(Hint(
            ".git-blame-ignore-revs not found — add to suppress noise in git blame".to_owned(),
        ));
    } else {
        let configured = std::process::Command::new("git")
            .current_dir(root)
            .args(["config", "blame.ignoreRevsFile"])
            .output()
            .ok()
            .and_then(|o| {
                if o.status.success() {
                    Some(String::from_utf8_lossy(&o.stdout).trim().to_owned())
                } else {
                    None
                }
            });
        if configured.as_deref() != Some(".git-blame-ignore-revs") {
            hints.push(Hint(
                "blame.ignoreRevsFile not set \
                 — run 'git config blame.ignoreRevsFile .git-blame-ignore-revs'"
                    .to_owned(),
            ));
        }
    }

    let (cfg, raw, problems) = configuration::load(root);
    hints.extend(problems.into_iter().map(Hint));

    let has_key = |key: &str| raw.contains_key(key);
    let has_versioning_key = |key: &str| {
        raw.get("versioning")
            .and_then(|v| v.as_table())
            .is_some_and(|t| t.contains_key(key))
    };
    let has_changelog_key = |key: &str| {
        raw.get("changelog")
            .and_then(|v| v.as_table())
            .is_some_and(|t| t.contains_key(key))
    };

    let default_cl = standard_changelog::ChangelogConfig::default();

    let scheme_label = match cfg.scheme {
        config::Scheme::Semver => "semver",
        config::Scheme::Calver => "calver",
        config::Scheme::Patch => "patch",
    };

    let scopes_value = match &cfg.scopes {
        ScopesConfig::None => "none".to_owned(),
        ScopesConfig::Auto => "auto".to_owned(),
        ScopesConfig::List(list) => format!("[{}]", list.len()),
    };

    let types_value = format!("[{}]", cfg.types.len());

    let hidden_value = {
        let h = cfg.changelog.hidden.as_ref().unwrap_or(&default_cl.hidden);
        format!("[{}]", h.len())
    };

    let rows = vec![
        ConfigRow {
            key: "scheme",
            value: scheme_label.to_owned(),
            from_file: has_key("scheme"),
        },
        ConfigRow {
            key: "strict",
            value: cfg.strict.to_string(),
            from_file: has_key("strict"),
        },
        ConfigRow {
            key: "scopes",
            value: scopes_value,
            from_file: has_key("scopes"),
        },
        ConfigRow {
            key: "tag_prefix",
            value: cfg.versioning.tag_prefix.clone(),
            from_file: has_versioning_key("tag_prefix"),
        },
        ConfigRow {
            key: "prerelease_tag",
            value: cfg.versioning.prerelease_tag.clone(),
            from_file: has_versioning_key("prerelease_tag"),
        },
        ConfigRow {
            key: "calver_format",
            value: cfg.versioning.calver_format.clone(),
            from_file: has_versioning_key("calver_format"),
        },
        ConfigRow {
            key: "types",
            value: types_value,
            from_file: has_key("types"),
        },
        ConfigRow {
            key: "hidden",
            value: hidden_value,
            from_file: has_changelog_key("hidden"),
        },
    ];

    (rows, hints)
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_config_section_defaults_have_from_file_false() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(".git-std.toml"), "").unwrap();
        std::fs::write(dir.path().join(".git-blame-ignore-revs"), "").unwrap();
        let (rows, _hints) = build_config_section(dir.path());
        let scheme = rows.iter().find(|r| r.key == "scheme").unwrap();
        assert!(!scheme.from_file, "scheme should be default when no file");
        assert_eq!(scheme.value, "semver");
    }

    #[test]
    fn build_config_section_file_values_have_from_file_true() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(".git-std.toml"), "scheme = \"calver\"\n").unwrap();
        let (rows, _hints) = build_config_section(dir.path());
        let scheme = rows.iter().find(|r| r.key == "scheme").unwrap();
        assert!(scheme.from_file, "scheme from file should be true");
        assert_eq!(scheme.value, "calver");
    }

    #[test]
    fn build_config_section_invalid_toml_produces_hint() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(".git-std.toml"), "[[invalid\n").unwrap();
        let (_rows, hints) = build_config_section(dir.path());
        assert!(
            hints.iter().any(|h| h.0.contains(".git-std.toml invalid")),
            "should produce hint for invalid TOML"
        );
    }

    #[test]
    fn build_config_section_hint_when_toml_absent() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(".git-blame-ignore-revs"), "").unwrap();
        let (_, hints) = build_config_section(dir.path());
        assert!(
            hints
                .iter()
                .any(|h| h.0.contains(".git-std.toml not found")),
            "should emit hint when .git-std.toml is absent"
        );
    }

    #[test]
    fn build_config_section_no_absent_hint_when_toml_present() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(".git-std.toml"), "").unwrap();
        std::fs::write(dir.path().join(".git-blame-ignore-revs"), "").unwrap();
        let (_, hints) = build_config_section(dir.path());
        assert!(
            hints
                .iter()
                .all(|h| !h.0.contains(".git-std.toml not found")),
            "should not emit absent hint when .git-std.toml exists"
        );
    }

    #[test]
    fn build_config_section_hint_when_blame_ignore_revs_absent() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(".git-std.toml"), "").unwrap();
        let (_, hints) = build_config_section(dir.path());
        assert!(
            hints
                .iter()
                .any(|h| h.0.contains(".git-blame-ignore-revs not found")),
            "should emit hint when .git-blame-ignore-revs is absent"
        );
    }

    #[test]
    fn build_config_section_hint_when_blame_config_missing() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(".git-std.toml"), "").unwrap();
        std::fs::write(dir.path().join(".git-blame-ignore-revs"), "").unwrap();
        // blame.ignoreRevsFile is not configured (no git repo, so git config returns nothing)
        let (_, hints) = build_config_section(dir.path());
        assert!(
            hints
                .iter()
                .any(|h| h.0.contains("blame.ignoreRevsFile not set")),
            "should emit hint when blame.ignoreRevsFile is not configured"
        );
    }
}
