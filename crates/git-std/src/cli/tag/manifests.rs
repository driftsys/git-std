use super::types::{refuse, require};
use anyhow::Result;
use standard_version::json::{PackageJsonError, json_field_text};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

/// Parsed files and whether they contain an authoritative version.
#[derive(Default)]
pub(super) struct ManifestVersions {
    pub paths: BTreeSet<PathBuf>,
    pub has_version: bool,
}

/// Validate structural fields before tolerant legacy version discovery. In a Cargo
/// workspace member that is not a package, only `Cargo.toml` counts.
pub(super) fn validate(
    root: &Path,
    workspace: &Path,
    expected: &str,
    is_monorepo: bool,
    is_member: bool,
) -> Result<ManifestVersions> {
    let mut observed = ManifestVersions::default();
    let toml_names: &[&str] = if is_member {
        &["Cargo.toml"]
    } else {
        &["Cargo.toml", "project.toml", "pyproject.toml"]
    };
    for &name in toml_names {
        let path = root.join(name);
        if !path.exists() {
            continue;
        }
        observed.paths.insert(path.clone());
        let file = path.strip_prefix(workspace).unwrap_or(&path).display();
        let content = std::fs::read_to_string(&path)?;
        let document = content
            .parse::<toml::Table>()
            .map_err(|e| refuse(format!("invalid {file}: {e}")))?;
        let mut unchecked = None;
        let fields: Vec<_> = match name {
            "Cargo.toml" => {
                let own = document.get("package").and_then(|v| v.get("version"));
                let shared = document
                    .get("workspace")
                    .and_then(|v| v.get("package"))
                    .and_then(|v| v.get("version"));
                // In a monorepo release with packages, the bump writes only the first of
                // two versions, and the other one can differ from the version of the root.
                if is_monorepo && own.is_some_and(toml::Value::is_str) {
                    unchecked = shared;
                }
                vec![own, shared]
            }
            // The bump writes the version of Poetry only if the project has none.
            "pyproject.toml" => {
                let project = document.get("project").and_then(|v| v.get("version"));
                let poetry = document.get("tool").and_then(|v| v.get("poetry"));
                vec![project.or_else(|| poetry.and_then(|v| v.get("version")))]
            }
            _ => vec![document.get("version")],
        };
        for field in fields.into_iter().flatten() {
            if name == "Cargo.toml"
                && field.get("workspace").and_then(toml::Value::as_bool) == Some(true)
            {
                continue;
            }
            let version = field
                .as_str()
                .ok_or_else(|| refuse(format!("version in {file} must be a string")))?;
            require(
                version == expected || unchecked.is_some_and(|other| std::ptr::eq(other, field)),
                format!("version mismatch in {file}: expected {expected}, found {version}"),
            )?;
            observed.has_version = true;
        }
    }
    if is_member {
        return Ok(observed);
    }
    let path = root.join("package.json");
    if path.exists() {
        observed.paths.insert(path.clone());
        let file = path.strip_prefix(workspace).unwrap_or(&path).display();
        let content = std::fs::read_to_string(&path)?;
        let version = json_field_text(&content, "version").map_err(|e| {
            refuse(match e {
                PackageJsonError::NotAnObject => format!("{file} must contain an object"),
                e => format!("invalid {file}: {e}"),
            })
        })?;
        if let Some(version) = version {
            let version: String = serde_json::from_str(version)
                .map_err(|_| refuse(format!("version in {file} must be a string")))?;
            require(
                version == expected,
                format!("version mismatch in {file}: expected {expected}, found {version}"),
            )?;
            observed.has_version = true;
        }
    }
    for name in ["project.json", "deno.json", "deno.jsonc"] {
        let path = root.join(name);
        if !path.exists() {
            continue;
        }
        observed.paths.insert(path.clone());
        let file = path.strip_prefix(workspace).unwrap_or(&path).display();
        let content = std::fs::read_to_string(&path)?;
        // The bump keeps a byte order mark, which the parser does not accept.
        let content = content.strip_prefix('\u{feff}').unwrap_or(&content);
        let document: serde_json::Value = jsonc_parser::parse_to_serde_value(
            content,
            &jsonc_parser::ParseOptions {
                allow_comments: true,
                allow_trailing_commas: true,
                allow_loose_object_property_names: false,
                allow_missing_commas: false,
                allow_single_quoted_strings: false,
                allow_hexadecimal_numbers: false,
                allow_unary_plus_numbers: false,
                allow_bare_decimal_point_numbers: false,
                allow_non_finite_numbers: false,
                allow_extended_string_escapes: false,
            },
        )
        .map_err(|e| refuse(format!("invalid {file}: {e}")))?;
        require(
            document.is_object(),
            format!("{file} must contain an object"),
        )?;
        if let Some(field) = document.get("version") {
            let version = field
                .as_str()
                .ok_or_else(|| refuse(format!("version in {file} must be a string")))?;
            require(
                version == expected,
                format!("version mismatch in {file}: expected {expected}, found {version}"),
            )?;
            observed.has_version = true;
        }
    }
    for name in ["pubspec.yaml", "project.yaml", "project.yml"] {
        let path = root.join(name);
        if !path.exists() {
            continue;
        }
        observed.paths.insert(path.clone());
        let file = path.strip_prefix(workspace).unwrap_or(&path).display();
        let documents = yaml_rust2::YamlLoader::load_from_str(&std::fs::read_to_string(&path)?)
            .map_err(|e| refuse(format!("invalid {file}: {e}")))?;
        require(
            documents.len() == 1,
            format!("{file} must contain one document"),
        )?;
        let document = documents[0]
            .as_hash()
            .ok_or_else(|| refuse(format!("{file} must contain a mapping")))?;
        if let Some(field) = document.get(&yaml_rust2::Yaml::String("version".into())) {
            let version = field
                .as_str()
                .ok_or_else(|| refuse(format!("version in {file} must be a string")))?;
            let version = if name == "pubspec.yaml" {
                version.split('+').next().unwrap_or(version)
            } else {
                version
            };
            require(
                version == expected,
                format!("version mismatch in {file}: expected {expected}, found {version}"),
            )?;
            observed.has_version = true;
        }
    }
    Ok(observed)
}
