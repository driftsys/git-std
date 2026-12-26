//! The version files that a bump would update, without a change to any file.

use std::fs;
use std::path::Path;

use standard_version::{
    CustomVersionFile, DetectedFile, PlainVersionFile, RegexVersionFile, VersionFile,
};

use super::{PackageVersions, all_ecosystems, plain, rust};

/// Detect version files through the ecosystem layer (read-only).
///
/// Uses each ecosystem's `detect()` gate and `version_file_engines()` to
/// find version files, mirroring the detection that [`write_versions`](super::write_versions) would
/// perform. Custom `[[version_files]]` are appended via the regex engine.
pub fn dry_run_version_files(
    root: &Path,
    custom_files: &[CustomVersionFile],
    packages: &PackageVersions,
) -> Vec<DetectedFile> {
    let ecosystems = all_ecosystems();
    let mut results: Vec<DetectedFile> = Vec::new();

    for eco in &ecosystems {
        if eco.name() == "plain" {
            continue;
        }
        if !eco.detect(root) {
            continue;
        }
        for engine in eco.version_file_engines() {
            for filename in engine.filenames() {
                let path = root.join(filename);
                if !path.exists() {
                    continue;
                }
                let content = match fs::read_to_string(&path) {
                    Ok(c) => c,
                    Err(_) => continue,
                };
                if !engine.detect(&content) {
                    continue;
                }
                let Some(old_version) = engine.read_version(&content) else {
                    continue;
                };
                results.push(DetectedFile {
                    path,
                    name: engine.name().to_string(),
                    old_version,
                });
            }
        }
        if eco.name() == "rust" {
            results.extend(rust::detect_workspace_manifests(root));
        }
    }

    for dir in plain::directories(root, custom_files, packages) {
        let path = dir.join("VERSION");
        if let Ok(content) = fs::read_to_string(&path)
            && PlainVersionFile.detect(&content)
            && let Some(old_version) = PlainVersionFile.read_version(&content)
        {
            results.push(DetectedFile {
                path,
                name: PlainVersionFile.name().to_string(),
                old_version,
            });
        }
    }

    // Append custom [[version_files]] via regex engine.
    for cf in custom_files {
        let engine = match RegexVersionFile::new(cf) {
            Ok(e) => e,
            Err(_) => continue,
        };
        let path = root.join(engine.path());
        if !path.exists() {
            continue;
        }
        let content = match fs::read_to_string(&path) {
            Ok(c) => c,
            Err(_) => continue,
        };
        if !engine.detect(&content) {
            continue;
        }
        let Some(old_version) = engine.read_version(&content) else {
            continue;
        };
        results.push(DetectedFile {
            path,
            name: engine.name(),
            old_version,
        });
    }

    results.sort_by(|left, right| left.path.cmp(&right.path));
    results.dedup_by(|left, right| left.path == right.path);
    results
}

/// The version in the `content` of the file `path`, as the built-in update for a file
/// with this name reads it.
pub(crate) fn built_in_version(path: &Path, content: &str) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    let ecosystems = all_ecosystems();
    let engines = ecosystems.iter().flat_map(|eco| eco.version_file_engines());
    let mut engines = engines.filter(|engine| engine.filenames().contains(&name));
    engines.find_map(|engine| engine.read_version(content))
}
