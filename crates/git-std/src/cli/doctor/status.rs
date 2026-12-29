use std::path::Path;

use super::{Hint, ToolVersion};

// ── constants ────────────────────────────────────────────────────────────────

const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

// ── Status section ────────────────────────────────────────────────────────────

fn git_version() -> Option<String> {
    let out = std::process::Command::new("git")
        .args(["--version"])
        .output()
        .ok()?;
    if out.status.success() {
        let s = String::from_utf8_lossy(&out.stdout);
        // "git version 2.43.0" → "2.43.0"
        s.trim()
            .strip_prefix("git version ")
            .map(str::trim)
            .map(String::from)
    } else {
        None
    }
}

fn git_lfs_version() -> Option<String> {
    let out = std::process::Command::new("git")
        .args(["lfs", "version"])
        .output()
        .ok()?;
    if out.status.success() {
        let s = String::from_utf8_lossy(&out.stdout);
        // "git-lfs/3.4.1 ..." → "3.4.1"
        let first = s.split_whitespace().next()?;
        first
            .strip_prefix("git-lfs/")
            .map(str::trim)
            .map(String::from)
    } else {
        None
    }
}

fn read_update_cache() -> Option<String> {
    // Read cached latest version from XDG_CONFIG_HOME/git-std/update-check.json
    // (written by the background update check from PR #383).
    let base = std::env::var("XDG_CONFIG_HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| std::env::var("HOME").ok().map(|h| format!("{h}/.config")))?;
    let path = std::path::PathBuf::from(base).join("git-std/update-check.json");
    let data = std::fs::read_to_string(path).ok()?;
    let val: serde_json::Value = serde_json::from_str(&data).ok()?;
    val.get("latest_version")?.as_str().map(String::from)
}

pub(super) fn build_status_section(root: &Path) -> (Vec<ToolVersion>, Vec<Hint>) {
    let mut tools = Vec::new();
    let mut hints = Vec::new();

    // git
    let git_ver = git_version();
    if git_ver.is_none() {
        hints.push(Hint(
            "git not found — install from https://git-scm.com".to_owned(),
        ));
    }
    tools.push(ToolVersion {
        name: "git",
        version: git_ver,
        update_notice: None,
    });

    // git-lfs (only when .gitattributes has filter=lfs). The error is reported
    // here only, although the hooks section reads the files too.
    let has_lfs = crate::cli::lfs::has_declarations(root).unwrap_or_else(|error| {
        hints.push(Hint(error.to_string()));
        false
    });
    if has_lfs {
        let lfs_ver = git_lfs_version();
        if lfs_ver.is_none() {
            hints.push(Hint(
                "git-lfs not found — required by .gitattributes".to_owned(),
            ));
        }
        tools.push(ToolVersion {
            name: "git-lfs",
            version: lfs_ver,
            update_notice: None,
        });
    }

    // git-std with optional update notice
    let update_notice = read_update_cache().and_then(|latest| {
        let cur = semver::Version::parse(CURRENT_VERSION).ok()?;
        let lat = semver::Version::parse(&latest).ok()?;
        if lat > cur {
            Some(format!("update available: {latest}"))
        } else {
            None
        }
    });

    tools.push(ToolVersion {
        name: "git-std",
        version: Some(CURRENT_VERSION.to_owned()),
        update_notice,
    });

    (tools, hints)
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_status_shows_git_std_version() {
        // Verify git-std always appears with its version
        let dir = tempfile::tempdir().unwrap();
        let (tools, _hints) = build_status_section(dir.path());
        let git_std = tools.iter().find(|t| t.name == "git-std");
        assert!(git_std.is_some(), "git-std must appear in status");
        assert_eq!(git_std.unwrap().version.as_deref(), Some(CURRENT_VERSION));
    }

    #[test]
    fn build_status_skips_lfs_without_gitattributes() {
        let dir = tempfile::tempdir().unwrap();
        let (tools, hints) = build_status_section(dir.path());
        assert!(
            tools.iter().all(|t| t.name != "git-lfs"),
            "git-lfs should not appear without .gitattributes filter=lfs"
        );
        assert!(
            hints.iter().all(|h| !h.0.contains("lfs")),
            "no lfs hint without filter=lfs"
        );
    }

    #[test]
    fn build_status_includes_lfs_when_gitattributes_has_filter() {
        let dir = tempfile::tempdir().unwrap();
        let status = std::process::Command::new("git")
            .arg("init")
            .current_dir(dir.path())
            .status()
            .expect("git init");
        assert!(status.success());
        std::fs::write(dir.path().join(".gitattributes"), "*.bin filter=lfs\n").unwrap();
        let (tools, _hints) = build_status_section(dir.path());
        assert!(
            tools.iter().any(|t| t.name == "git-lfs"),
            "git-lfs should appear when .gitattributes has filter=lfs"
        );
    }
}
