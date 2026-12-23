use std::ffi::OsString;

use super::stash::git_output;

/// Fetch staged file paths matching the given `--diff-filter`.
///
/// Returns raw file paths from
/// `git diff --cached --name-only -z --diff-filter=<filter>` relative to the
/// working tree root, or an error when Git cannot inspect the index. The `-z`
/// option stops Git from quoting names with non-ASCII characters (#606).
///
/// On Unix each name keeps the bytes that Git reports, so a hook command gets
/// a name that is not valid UTF-8 unchanged (#677).
pub(super) fn fetch_staged(filter: &str) -> Result<Vec<OsString>, String> {
    let output = git_output(
        &[
            "diff",
            "--cached",
            "--name-only",
            "-z",
            &format!("--diff-filter={filter}"),
        ],
        "failed to inspect staged files",
    )?;
    Ok(output
        .split(|byte| *byte == 0)
        .filter(|name| !name.is_empty())
        .map(raw_name)
        .collect())
}

#[cfg(unix)]
fn raw_name(name: &[u8]) -> OsString {
    std::os::unix::ffi::OsStringExt::from_vec(name.to_vec())
}

/// Git for Windows reports names as UTF-8.
#[cfg(not(unix))]
fn raw_name(name: &[u8]) -> OsString {
    String::from_utf8_lossy(name).into_owned().into()
}

/// Convert staged names to text, for glob matching and for fix mode.
///
/// A name that is not valid UTF-8 gets replacement characters. Fix mode never
/// uses such a name, because [`super::stash::ensure_utf8_staged_paths`] stops it first.
pub(super) fn lossy_names(names: &[OsString]) -> Vec<String> {
    names
        .iter()
        .map(|name| name.to_string_lossy().into_owned())
        .collect()
}
