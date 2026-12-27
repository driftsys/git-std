//! The configuration that `doctor` shows, and the hints about `.git-std.toml`.

use std::path::Path;

use crate::config::{self, ProjectConfig, UnknownKeys};

/// The configuration of `root`, the content of its file, and the hints.
///
/// A file that cannot be used gives the defaults and an empty content. A file
/// in which only keys are unknown still applies.
pub(super) fn load(root: &Path) -> (ProjectConfig, toml::Table, Vec<String>) {
    let (loaded, hint) = match config::read(root) {
        Ok(Some(content)) => match config::parse(&content, UnknownKeys::Report) {
            Ok(loaded) => {
                let hint = loaded
                    .unknown_keys
                    .as_ref()
                    .map(|keys| format!(".git-std.toml: {keys}"));
                (Some(loaded), hint)
            }
            Err(problems) => (None, Some(format!(".git-std.toml invalid: {problems}"))),
        },
        Ok(None) => (
            None,
            Some(".git-std.toml not found — using defaults".to_owned()),
        ),
        Err(message) => (None, Some(message)),
    };
    let (config, table) = match loaded {
        Some(loaded) => (loaded.config, loaded.table),
        None => (config::default_config(), toml::Table::new()),
    };
    (config, table, hint.into_iter().collect())
}
