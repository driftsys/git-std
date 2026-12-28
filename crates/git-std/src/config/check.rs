//! The check of the content of `.git-std.toml`: the keys that git-std knows,
//! the type of each value, and the values that a key permits.

use std::fmt;

use toml::{Table, Value};

/// What the value of a key must be.
pub(super) enum Kind {
    Text,
    Flag,
    TextList,
    /// One of the versioning schemes.
    Scheme,
    /// `"auto"` or a list of strings.
    Scopes,
    /// A table with any keys and string values.
    TextTable,
    /// A table with these keys.
    Table(&'static [Key]),
    /// A list of tables with these keys, of which some are required.
    Entries(&'static [Key], &'static [&'static str]),
}

/// A known key and its kind.
pub(super) type Key = (&'static str, Kind);

const VERSION_FILE: &[Key] = &[("path", Kind::Text), ("regex", Kind::Text)];

const CHANGELOG: &[Key] = &[
    ("title", Kind::Text),
    ("hidden", Kind::TextList),
    ("bug_url", Kind::Text),
    ("sections", Kind::TextTable),
];

const VERSIONING: &[Key] = &[
    ("tag_prefix", Kind::Text),
    ("prerelease_tag", Kind::Text),
    ("calver_format", Kind::Text),
    ("tag_template", Kind::Text),
];

const PACKAGE: &[Key] = &[
    ("name", Kind::Text),
    ("path", Kind::Text),
    ("scheme", Kind::Scheme),
    (
        "version_files",
        Kind::Entries(VERSION_FILE, &["path", "regex"]),
    ),
    ("changelog", Kind::Table(CHANGELOG)),
];

/// The keys of the root of the file.
pub(super) const ROOT: &[Key] = &[
    ("$schema", Kind::Text),
    ("scheme", Kind::Scheme),
    ("types", Kind::TextList),
    ("scopes", Kind::Scopes),
    ("strict", Kind::Flag),
    ("monorepo", Kind::Flag),
    ("release_branch", Kind::Text),
    ("refs_required", Kind::TextList),
    ("default_scope", Kind::Text),
    ("versioning", Kind::Table(VERSIONING)),
    ("changelog", Kind::Table(CHANGELOG)),
    (
        "version_files",
        Kind::Entries(VERSION_FILE, &["path", "regex"]),
    ),
    ("packages", Kind::Entries(PACKAGE, &["name", "path"])),
];

/// A problem in the content of the file.
#[derive(Debug, PartialEq)]
pub(super) enum Problem {
    /// A value that no command can use, or a required key that is missing.
    Invalid(String),
    /// The path of a key that this version of git-std does not know.
    UnknownKey(String),
    /// The key `scheme` of `[versioning]`. git-std 0.3.0 to 0.12.2 wrote this
    /// key with `bump --stable`, and no version read it.
    SchemeOfVersioning(SchemeAdvice),
}

/// What to do with the key `scheme` of `[versioning]`.
#[derive(Debug, PartialEq)]
pub(super) enum SchemeAdvice {
    /// The top of the file has a permitted `scheme`, which applies.
    Delete,
    /// The top of the file has a `scheme` that is not permitted.
    DeleteAndCorrect,
    /// The value is `"patch"`, which older versions wrote, and the top of the
    /// file has no `scheme`.
    MovePatch,
    /// Another value, which may not be a scheme, and no `scheme` at the top.
    DeleteOrSet,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Problem::Invalid(text) => f.write_str(text),
            Problem::UnknownKey(path) => write!(
                f,
                "unknown key {path} (git-std {} does not use it)",
                env!("CARGO_PKG_VERSION")
            ),
            Problem::SchemeOfVersioning(advice) => {
                let advice = match advice {
                    SchemeAdvice::Delete => "delete it, the scheme at the top of the file applies",
                    SchemeAdvice::DeleteAndCorrect => {
                        "delete it, and correct scheme at the top of the file"
                    }
                    SchemeAdvice::MovePatch => "move scheme = \"patch\" to the top of the file",
                    SchemeAdvice::DeleteOrSet => "delete it, or set scheme at the top of the file",
                };
                write!(
                    f,
                    "versioning.scheme has no effect, because git-std reads scheme only at \
                     the top of the file and in [[packages]] (older versions of git-std wrote this key with \
                     bump --stable): {advice}"
                )
            }
        }
    }
}

/// The problems of `table`, in the order of the file, with the problem of the
/// calver format last.
///
/// A message names a key by its path from the root. The entries of a list
/// count from 1: `packages[2].name` is the name of the second package. A key
/// that is not a bare TOML key, and a string value, are in quotes with their
/// control characters escaped.
pub(super) fn problems(table: &Table) -> Vec<Problem> {
    let mut problems = Vec::new();
    check_table(table, ROOT, "", &mut problems);
    if let Some(scheme) = table.get("scheme") {
        let is_permitted = is_permitted_scheme(scheme);
        for problem in &mut problems {
            if let Problem::SchemeOfVersioning(advice) = problem {
                *advice = if is_permitted {
                    SchemeAdvice::Delete
                } else {
                    SchemeAdvice::DeleteAndCorrect
                };
            }
        }
    }
    check_calver_format(table, &mut problems);
    problems
}

/// Whether `value` is one of the versioning schemes.
fn is_permitted_scheme(value: &Value) -> bool {
    matches!(value.as_str(), Some("semver" | "calver" | "patch"))
}

fn check_table(table: &Table, keys: &[Key], prefix: &str, problems: &mut Vec<Problem>) {
    for (name, value) in table {
        let path = format!("{prefix}{}", shown(name));
        match keys.iter().find(|(known, _)| known == name) {
            Some((_, kind)) => check_value(value, kind, &path, problems),
            None if path == "versioning.scheme" => {
                let advice = match value.as_str() {
                    Some("patch") => SchemeAdvice::MovePatch,
                    _ => SchemeAdvice::DeleteOrSet,
                };
                problems.push(Problem::SchemeOfVersioning(advice));
            }
            None => problems.push(Problem::UnknownKey(path)),
        }
    }
}

/// The key as a message shows it: as it is if TOML permits it without quotes
/// or if it is `$schema`, else in quotes with control characters escaped.
fn shown(key: &str) -> String {
    let is_bare = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    if key == "$schema" || (!key.is_empty() && key.chars().all(is_bare)) {
        key.to_owned()
    } else {
        format!("{key:?}")
    }
}

fn check_value(value: &Value, kind: &Kind, path: &str, problems: &mut Vec<Problem>) {
    let mut expect = |is_valid: bool, expected: &str, found: &Value| {
        if !is_valid {
            let found = describe(found);
            problems.push(Problem::Invalid(format!(
                "{path} must be {expected}, found {found}"
            )));
        }
    };
    match (kind, value) {
        (Kind::Text, _) => expect(value.is_str(), "a string", value),
        (Kind::Flag, _) => expect(value.is_bool(), "a boolean", value),
        (Kind::Scheme, _) => {
            expect(
                is_permitted_scheme(value),
                "\"semver\", \"calver\" or \"patch\"",
                value,
            );
        }
        (Kind::Scopes, Value::Array(items)) | (Kind::TextList, Value::Array(items)) => {
            check_strings(items.iter().enumerate(), path, problems);
        }
        (Kind::Scopes, _) => {
            let is_auto = value.as_str() == Some("auto");
            expect(is_auto, "\"auto\" or a list of strings", value);
        }
        (Kind::TextList, _) => expect(false, "a list of strings", value),
        (Kind::TextTable, Value::Table(table)) => {
            for (name, value) in table {
                let path = format!("{path}.{}", shown(name));
                if !value.is_str() {
                    let found = describe(value);
                    problems.push(Problem::Invalid(format!(
                        "{path} must be a string, found {found}"
                    )));
                }
            }
        }
        (Kind::Table(keys), Value::Table(table)) => {
            check_table(table, keys, &format!("{path}."), problems);
        }
        (Kind::TextTable | Kind::Table(_), _) => expect(false, "a table", value),
        (Kind::Entries(keys, required), Value::Array(entries)) => {
            for (index, entry) in entries.iter().enumerate() {
                let path = format!("{path}[{}]", index + 1);
                let Some(table) = entry.as_table() else {
                    let found = describe(entry);
                    problems.push(Problem::Invalid(format!(
                        "{path} must be a table, found {found}"
                    )));
                    continue;
                };
                check_table(table, keys, &format!("{path}."), problems);
                for key in required.iter().filter(|key| !table.contains_key(**key)) {
                    problems.push(Problem::Invalid(format!("{path}.{key} is required")));
                }
            }
        }
        (Kind::Entries(..), _) => expect(false, "a list of tables", value),
    }
}

fn check_strings<'a>(
    items: impl Iterator<Item = (usize, &'a Value)>,
    path: &str,
    problems: &mut Vec<Problem>,
) {
    for (index, item) in items.filter(|(_, item)| !item.is_str()) {
        let found = describe(item);
        problems.push(Problem::Invalid(format!(
            "{path}[{}] must be a string, found {found}",
            index + 1
        )));
    }
}

/// With the scheme `calver` at the root, the format must be one that git-std
/// can use. A format that only a package uses is checked when it is used.
fn check_calver_format(table: &Table, problems: &mut Vec<Problem>) {
    if table.get("scheme").and_then(Value::as_str) != Some("calver") {
        return;
    }
    let format = table
        .get("versioning")
        .and_then(|versioning| versioning.get("calver_format"))
        .and_then(Value::as_str);
    if let Some(format) = format
        && let Err(e) = standard_version::calver::validate_format(format)
    {
        // The escapes of the quoted format: an apostrophe stays as it is.
        let quoted = format!("{:?}", e.to_string());
        let error = &quoted[1..quoted.len() - 1];
        problems.push(Problem::Invalid(format!(
            "versioning.calver_format {format:?} cannot be used: {error}"
        )));
    }
}

/// The value as a message shows it: a string in quotes with control characters
/// escaped, else the type.
fn describe(value: &Value) -> String {
    match value {
        Value::String(text) => format!("the string {text:?}"),
        Value::Integer(_) => "an integer".to_owned(),
        Value::Float(_) => "a float".to_owned(),
        Value::Boolean(_) => "a boolean".to_owned(),
        Value::Datetime(_) => "a date or time".to_owned(),
        Value::Array(_) => "a list".to_owned(),
        Value::Table(_) => "a table".to_owned(),
    }
}
