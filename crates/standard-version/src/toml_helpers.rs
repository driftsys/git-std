//! Reads and writes of one value in a TOML file, by its keys.
//!
//! Used by the engines for `Cargo.toml`, `pyproject.toml` and `project.toml`. The
//! parser finds the value in each TOML form: under a header, as a dotted key or in an
//! inline table. A file that is not valid TOML has no value.

use std::ops::Range;

use toml::de::{DeTable, DeValue};

use crate::version_file::VersionFileError;

/// The value of a key.
pub(crate) enum Value {
    /// A string, and the place of the text between its quotes.
    String(String, Range<usize>),
    /// A table, also an inline one or one from a dotted key.
    Table,
    /// An array, also an array of tables, whose place is a header.
    Array,
    /// Any other value, and its place.
    Other(Range<usize>),
}

/// The value at `keys` in `content`, if there is one.
pub(crate) fn find(content: &str, keys: &[&str]) -> Option<Value> {
    let document = DeTable::parse(content).ok()?;
    let (last, tables) = keys.split_last()?;
    let mut table = document.get_ref();
    for key in tables {
        table = table.get(*key)?.get_ref().as_table()?;
    }
    let value = table.get(*last)?;
    let span = value.span();
    Some(match value.get_ref() {
        DeValue::String(text) => {
            let source = &content[span.clone()];
            let is_multiline = source.starts_with("\"\"\"") || source.starts_with("'''");
            let quotes = if is_multiline { 3 } else { 1 };
            Value::String(text.to_string(), span.start + quotes..span.end - quotes)
        }
        DeValue::Table(_) => Value::Table,
        DeValue::Array(_) => Value::Array,
        _ => Value::Other(span),
    })
}

/// The string at `keys` in `content`.
pub(crate) fn read_string(content: &str, keys: &[&str]) -> Option<String> {
    match find(content, keys)? {
        Value::String(text, _) => Some(text),
        _ => None,
    }
}

/// Replace the text between the quotes of the string at `keys`. All other text, also
/// comments, quotes and line ends, stays as it is.
pub(crate) fn write_string(
    content: &str,
    keys: &[&str],
    new_text: &str,
) -> Result<String, VersionFileError> {
    match find(content, keys) {
        Some(Value::String(_, place)) => Ok(replace(content, place, new_text)),
        _ => Err(VersionFileError::NoVersionField),
    }
}

/// `content` with `new_text` in `place`.
pub(crate) fn replace(content: &str, place: Range<usize>, new_text: &str) -> String {
    let mut updated = content.to_string();
    updated.replace_range(place, new_text);
    updated
}
