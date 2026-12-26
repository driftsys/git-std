//! The results for the files that npm, yarn or poetry writes.

use std::path::{Path, PathBuf};

use standard_version::UpdateResult;

use super::Ecosystem;

/// The version in each file of `eco` in `root`, read before a tool writes it.
pub(super) fn versions_in(eco: &dyn Ecosystem, root: &Path) -> Vec<(PathBuf, String)> {
    let Some(engine) = eco.version_file_engine() else {
        return Vec::new();
    };
    let files = eco.version_files().iter().map(|name| root.join(name));
    files
        .filter_map(|path| {
            let content = std::fs::read_to_string(&path).ok()?;
            Some((path, engine.read_version(&content)?))
        })
        .collect()
}

/// The results for `written`, the files that a tool wrote. `before` comes from
/// [`versions_in`].
pub(super) fn results(
    eco: &dyn Ecosystem,
    before: &[(PathBuf, String)],
    written: &[PathBuf],
) -> Vec<UpdateResult> {
    let Some(engine) = eco.version_file_engine() else {
        return Vec::new();
    };
    let results = written.iter().filter_map(|path| {
        let (_, old_version) = before.iter().find(|(file, _)| file == path)?;
        let content = std::fs::read_to_string(path).ok()?;
        Some(UpdateResult {
            path: path.clone(),
            name: engine.name().to_string(),
            old_version: old_version.clone(),
            new_version: engine.read_version(&content)?,
            extra: None,
        })
    });
    results.collect()
}

/// Give each of `results` the old version from `before`, which comes from
/// [`versions_in`].
pub(super) fn keep_old_versions(before: &[(PathBuf, String)], results: &mut [UpdateResult]) {
    for result in results {
        if let Some((_, version)) = before.iter().find(|(path, _)| *path == result.path) {
            result.old_version = version.clone();
        }
    }
}

/// Name each file in `written` once in `results`. An entry in `version_files` can write
/// such a file again.
pub(super) fn name_once(results: &mut Vec<UpdateResult>, written: &[PathBuf]) {
    for path in written {
        let is_same = |result: &UpdateResult| &result.path == path;
        let Some(first) = results.iter().position(is_same) else {
            continue;
        };
        let later = results.split_off(first + 1);
        for result in later {
            if is_same(&result) {
                results[first].new_version = result.new_version;
            } else {
                results.push(result);
            }
        }
    }
}
