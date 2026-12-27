//! Reads the manifests that give the packages of a monorepo and their dependencies.

use std::io;
use std::path::{Path, PathBuf};

use serde_json::Value;

/// A manifest that cannot be read or that is not valid.
#[derive(Debug)]
pub struct InvalidManifest {
    pub path: PathBuf,
    pub cause: io::Error,
}

/// Reads manifests, and keeps the first one that is not valid.
#[derive(Debug, Default)]
pub(super) struct ManifestReader {
    pub(super) invalid: Option<InvalidManifest>,
}

impl ManifestReader {
    /// The value of the JSON manifest in `path`.
    pub(super) fn json(&mut self, path: &Path) -> Option<Value> {
        self.read(path, "JSON", |content| parse_json(path, content))
    }

    /// The string in the field `name` of the JSON manifest in `path`.
    pub(super) fn json_name(&mut self, path: &Path) -> Option<String> {
        self.json(path)?.get("name")?.as_str().map(String::from)
    }

    /// The value of the TOML manifest in `path`.
    pub(super) fn toml(&mut self, path: &Path) -> Option<toml::Table> {
        self.read(path, "TOML", |content| content.parse().ok())
    }

    fn read<T>(
        &mut self,
        path: &Path,
        format: &str,
        parse: impl Fn(&str) -> Option<T>,
    ) -> Option<T> {
        if !path.is_file() {
            return None;
        }
        let result = std::fs::read_to_string(path).and_then(|content| {
            let cause = || io::Error::other(syntax_cause(path, &content, format));
            parse(&content).ok_or_else(cause)
        });
        result.map_err(|cause| self.refuse(path, cause)).ok()
    }

    /// Report that the manifest in `path` cannot be used.
    pub(super) fn refuse(&mut self, path: &Path, cause: io::Error) {
        let path = path.to_path_buf();
        self.invalid.get_or_insert(InvalidManifest { path, cause });
    }
}

/// Why a file with `content` cannot be used if its `format`, TOML or JSON, is not valid.
pub(crate) fn syntax_cause(path: &Path, content: &str, format: &str) -> String {
    let is_package_json = path.ends_with("package.json");
    let advice = if is_package_json && standard_version::json::is_valid_jsonc(content) {
        ": remove comments, trailing commas and other extensions of JSON, also if the package \
         manager accepts them"
    } else {
        ""
    };
    format!("it is not a valid {format} file{advice}")
}

/// The value of the JSON manifest with the name in `path`. As for npm, a `package.json`
/// must be strict JSON, but it can start with a byte order mark. The other manifests can
/// have all that a bump accepts in them.
pub(crate) fn parse_json(path: &Path, content: &str) -> Option<Value> {
    if path.ends_with("package.json") {
        standard_version::jsonc::parse_package_json(content)
    } else {
        standard_version::jsonc::parse(content)
    }
}
