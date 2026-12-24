//! The configuration of a new stable branch.

use toml_edit::{DocumentMut, Item, TableLike, TomlError, Value};

/// Set the global scheme of a `.git-std.toml` to `patch`, and the scheme of each
/// package that has its own. A calver package keeps its scheme, because it has
/// no patch releases of an older version. Comments and other settings stay.
pub(super) fn with_patch_scheme(config: &str) -> Result<String, TomlError> {
    // Parse the whole file, so that an error has the correct line number.
    config.parse::<DocumentMut>()?;
    // Editors read a `#:schema` directive only in the first line.
    let (directive, settings) = match config.split_once('\n') {
        Some((line, rest)) if line.starts_with("#:") => (format!("{}\n", line.trim_end()), rest),
        _ => (String::new(), config),
    };
    let mut document: DocumentMut = settings.parse()?;
    match document.get_mut("packages") {
        Some(Item::ArrayOfTables(packages)) => {
            for package in packages.iter_mut() {
                set_package_scheme(package);
            }
        }
        Some(Item::Value(Value::Array(packages))) => {
            for package in packages.iter_mut().filter_map(Value::as_inline_table_mut) {
                set_package_scheme(package);
            }
        }
        _ => {}
    }
    set_patch(document.entry("scheme").or_insert(Item::None));
    Ok(format!("{directive}{document}"))
}

fn set_package_scheme(package: &mut dyn TableLike) {
    if let Some(scheme) = package.get_mut("scheme")
        && scheme.as_str() != Some("calver")
    {
        set_patch(scheme);
    }
}

/// Replace the value and keep the space and the comment around it.
fn set_patch(scheme: &mut Item) {
    let mut patch = Value::from("patch");
    if let Some(old) = scheme.as_value() {
        *patch.decor_mut() = old.decor().clone();
    }
    *scheme = Item::Value(patch);
}
