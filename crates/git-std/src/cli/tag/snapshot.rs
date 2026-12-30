use super::{
    links::{Target, Tree, is_regular},
    sources::{self, Refused},
    types::{refuse, require},
};
use crate::{
    config::{self, ProjectConfig, UnknownKeys},
    git::release_refs as git,
};
use anyhow::{Context, Result};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Component, Path},
};

pub(super) const MANIFESTS: &[&str] = &[
    "Cargo.toml",
    "package.json",
    "deno.json",
    "deno.jsonc",
    "pyproject.toml",
    "pubspec.yaml",
    "gradle.properties",
    "project.toml",
    "project.json",
    "project.yaml",
    "project.yml",
    "VERSION",
];

/// Refuse a path of a Git tree that is not below the root of the tree, or that
/// contains `.` or an empty part. `Path::components` ignores most of these.
fn safe_path(path: &str) -> Result<()> {
    require(
        !path.contains('\\')
            && !path.split('/').any(|part| part.is_empty() || part == ".")
            && Path::new(path)
                .components()
                .all(|c| matches!(c, Component::Normal(_))),
        format!("unsafe release source path: {path}"),
    )
}

/// Convert a configured path to the form of a path in a Git tree, without `./`
/// and without a slash at the end.
///
/// Refuse a path that is not below the directory that it is relative to.
pub(super) fn configured_path(path: &str) -> Result<String> {
    let parts: Vec<_> = path
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    let relative = parts.join("/");
    require(
        !path.starts_with('/'),
        format!("unsafe release source path: {path}"),
    )?;
    safe_path(&relative).map_err(|_| refuse(format!("unsafe release source path: {path}")))?;
    Ok(relative)
}

/// Convert the path of a package or workspace member. Unlike other paths,
/// it can name the root of the tree, as `.`.
pub(super) fn package_path(path: &str) -> Result<String> {
    if path.starts_with('.') && path.split('/').all(|part| part.is_empty() || part == ".") {
        return Ok(String::new());
    }
    configured_path(path)
}

/// The files of a release commit that the checks read.
pub(super) struct Snapshot {
    directory: tempfile::TempDir,
    paths: BTreeSet<String>,
    refused: BTreeMap<String, Refused>,
}

impl Snapshot {
    pub fn path(&self) -> &Path {
        self.directory.path()
    }

    /// Tree paths of the files written to the snapshot.
    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.paths.iter().map(String::as_str)
    }

    /// Why the file `path` of the tree cannot give the version of a release.
    pub fn refused(&self, path: &str) -> Option<&Refused> {
        self.refused.get(path)
    }
}

pub(super) fn inspect(
    root: &Path,
    oid: &str,
    diagnostics: &mut Vec<String>,
) -> Result<(Snapshot, ProjectConfig)> {
    let listing = git::bytes(root, &["ls-tree", "-rz", oid])?;
    let mut tree = Tree {
        root,
        entries: BTreeMap::new(),
    };
    for entry in listing.split(|b| *b == 0).filter(|e| !e.is_empty()) {
        let text = std::str::from_utf8(entry).map_err(|_| refuse("non-UTF-8 release tree path"))?;
        let (metadata, path) = text.split_once('\t').context("invalid Git tree entry")?;
        let fields: Vec<_> = metadata.split_whitespace().collect();
        tree.entries.insert(path, (fields[0], fields[2]));
    }
    let config_source = read_config(&tree)?;
    // The file is in the commit and cannot be corrected, so the key that older
    // versions wrote does not stop the tags.
    let unknown_keys = UnknownKeys::StopExceptSchemeOfVersioning;
    let loaded = config::parse(&config_source, unknown_keys).map_err(|problems| {
        refuse(format!(
            "in the release commit, invalid .git-std.toml: {problems}"
        ))
    })?;
    if let Some(keys) = loaded.unknown_keys {
        diagnostics.push(format!("in the release commit, .git-std.toml: {keys}"));
    }
    let config = loaded.config;
    config::check_version_file_patterns(&config)
        .map_err(|message| refuse(format!("in the release commit, {message}")))?;
    let sources = sources::configured(&config)?;
    let mut writer = Writer {
        root,
        directory: tempfile::tempdir().context("cannot create release snapshot")?,
        names: BTreeSet::new(),
        paths: BTreeSet::new(),
    };
    let mut refused = BTreeMap::new();
    for (&path, &(mode, blob)) in &tree.entries {
        let filename = Path::new(path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("");
        let is_configured = sources.iter().any(|source| source.matches(path));
        if path != ".git-std.toml" && !is_configured && !MANIFESTS.contains(&filename) {
            continue;
        }
        safe_path(path)?;
        if is_regular(mode) {
            writer.write(path, blob)?;
            continue;
        }
        // A bump does not write a link, and ignores what is not a file. Read the
        // file that the link leads to, so that it cannot hide an old version.
        if let Target::File(_, target) = tree.resolve(path)? {
            writer.write(path, target)?;
            if is_configured {
                refused.insert(path.to_string(), Refused::link(path));
            }
        }
    }
    for (path, file, reason) in sources::indirect(&tree, &sources)? {
        if let Some((_, blob)) = file {
            safe_path(&path)?;
            writer.write(&path, blob)?;
        }
        refused.insert(path, reason);
    }
    validate_workspace_paths(writer.directory.path(), &tree)?;
    let snapshot = Snapshot {
        directory: writer.directory,
        paths: writer.paths,
        refused,
    };
    Ok((snapshot, config))
}

/// The content of `.git-std.toml` in `tree`, or an empty string if the tree has
/// no such path.
fn read_config(tree: &Tree) -> Result<String> {
    let entry = tree.entries.get(".git-std.toml");
    require(
        entry.is_none_or(|(mode, _)| is_regular(mode))
            && tree.below(".git-std.toml").next().is_none(),
        "in the release commit, .git-std.toml must be a regular file",
    )?;
    let Some(&(_, blob)) = entry else {
        return Ok(String::new());
    };
    String::from_utf8(git::bytes(tree.root, &["cat-file", "blob", blob])?).map_err(|e| {
        refuse(format!(
            "in the release commit, cannot read .git-std.toml: not valid UTF-8: {e}"
        ))
    })
}

/// The content of the object `blob` for the file `path`, which is no LFS pointer.
pub(super) fn source_content(root: &Path, path: &str, blob: &str) -> Result<Vec<u8>> {
    let content = git::bytes(root, &["cat-file", "blob", blob])?;
    require(
        !content.starts_with(b"version https://git-lfs.github.com/spec/v1"),
        format!("LFS pointer cannot supply release version: {path}"),
    )?;
    Ok(content)
}

struct Writer<'a> {
    root: &'a Path,
    directory: tempfile::TempDir,
    paths: BTreeSet<String>,
    names: BTreeSet<(String, String)>,
}

impl Writer<'_> {
    /// Write the object `blob` as the file `path` of the snapshot.
    fn write(&mut self, path: &str, blob: &str) -> Result<()> {
        // Include directory prefixes: case-colliding directories also lose identity.
        let parts: Vec<_> = path.split('/').collect();
        for i in 1..=parts.len() {
            let name = parts[..i].join("/");
            let folded = name.to_lowercase();
            if let Some((_, original)) = self.names.iter().find(|(key, _)| key == &folded) {
                require(
                    original == &name,
                    format!("case-colliding release source: {path}"),
                )?;
            } else {
                self.names.insert((folded, name));
            }
        }
        let content = source_content(self.root, path, blob)?;
        let target = self.directory.path().join(path);
        std::fs::create_dir_all(target.parent().context("missing source parent")?)?;
        std::fs::write(target, content)?;
        self.paths.insert(path.to_owned());
        Ok(())
    }
}

// Validate discovery inputs before existing workspace discovery can follow them.
fn validate_workspace_paths(root: &Path, tree: &Tree) -> Result<()> {
    let cargo = root.join("Cargo.toml");
    if cargo.exists() {
        let manifest = std::fs::read_to_string(cargo)?
            .parse::<toml::Table>()
            .map_err(|e| refuse(format!("invalid Cargo.toml: {e}")))?;
        if let Some(members) = manifest
            .get("workspace")
            .and_then(|w| w.get("members"))
            .and_then(toml::Value::as_array)
        {
            for member in members {
                package_path(
                    member
                        .as_str()
                        .ok_or_else(|| refuse("workspace member must be a path"))?,
                )?;
            }
        }
    }
    for name in ["package.json", "deno.json", "deno.jsonc"] {
        let path = root.join(name);
        if !path.exists() {
            continue;
        }
        // The discovery does not follow a manifest that it cannot parse.
        let content = std::fs::read_to_string(&path)?;
        let Some(manifest) = crate::config::parse_json(&path, &content) else {
            continue;
        };
        let (key, object_key) = if name == "package.json" {
            ("workspaces", "packages")
        } else {
            ("workspace", "members")
        };
        let members = manifest.get(key);
        if let Some(members) = members.and_then(|m| {
            m.as_array()
                .or_else(|| m.get(object_key).and_then(serde_json::Value::as_array))
        }) {
            for member in members {
                let member = member
                    .as_str()
                    .ok_or_else(|| refuse("workspace member must be a path"))?;
                if name == "package.json" {
                    let (path, is_exclusion) = crate::config::split_entry(member);
                    if !is_exclusion && !path.is_empty() {
                        package_path(path)?;
                    }
                } else {
                    let path = package_path(member)?;
                    // A pattern or an exclusion names no directory.
                    if !path.is_empty()
                        && !member.starts_with('!')
                        && !path.contains(['*', '?'])
                        && matches!(
                            tree.resolve(&path)?,
                            Target::Directory(_) | Target::Submodule
                        )
                    {
                        std::fs::create_dir_all(root.join(path))?;
                    }
                }
            }
        }
    }
    Ok(())
}
