//! The values of a JSON file: with comments, such as `deno.json`, or a `package.json`.

use std::collections::HashMap;

use jsonc_parser::ast::Value;
use serde_json::value::RawValue;

use crate::json::{JsonString, is_valid_json, parse_jsonc, without_mark};

/// The value in `content`, or `None` if [`is_valid_jsonc`](crate::json::is_valid_jsonc)
/// refuses it. An empty file gives `null`, and so does a number that JSON does not have.
/// As in JavaScript, the last one of several fields with one name counts.
pub fn parse(content: &str) -> Option<serde_json::Value> {
    let value = parse_jsonc(content).ok()?;
    Some(value.map_or(serde_json::Value::Null, convert))
}

/// The value of a `package.json`, or `None` if [`is_valid_json`] refuses `content`. A value
/// that is not an object gives `null`.
///
/// A top-level field is left out if `serde_json` cannot convert it, for example because it
/// contains `"\ud800"` or `1e999`. npm accepts such a file.
pub fn parse_package_json(content: &str) -> Option<serde_json::Value> {
    if !is_valid_json(content) {
        return None;
    }
    let fields = serde_json::from_str::<HashMap<JsonString, &RawValue>>(without_mark(content));
    let Ok(fields) = fields else {
        return Some(serde_json::Value::Null);
    };
    let field = |(JsonString(name), value): (JsonString, &RawValue)| {
        let name = String::from_utf8(name).ok()?;
        let value: serde_json::Value = serde_json::from_str(value.get()).ok()?;
        Some((name, value))
    };
    Some(fields.into_iter().filter_map(field).collect())
}

fn convert(value: Value<'_>) -> serde_json::Value {
    match value {
        Value::StringLit(text) => text.value.into_owned().into(),
        Value::NumberLit(number) => number
            .value
            .parse()
            .map_or(serde_json::Value::Null, serde_json::Value::Number),
        Value::BooleanLit(boolean) => boolean.value.into(),
        Value::Object(object) => {
            let fields = object.properties.into_iter();
            fields
                .map(|field| (field.name.into_string(), convert(field.value)))
                .collect()
        }
        Value::Array(array) => array.elements.into_iter().map(convert).collect(),
        Value::NullKeyword(_) => serde_json::Value::Null,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::is_valid_jsonc;

    #[test]
    fn a_value_has_the_fields_of_the_file() {
        let content =
            "\u{feff}// c\n{'a': [1, 0xff, 1e999, true, null, \"\\u00e9\",] b: 1, \"b\": {}}";
        let expected = serde_json::json!({"a": [1, null, null, true, null, "\u{e9}"], "b": {}});
        assert_eq!(parse(content), Some(expected));
        assert_eq!(parse(""), Some(serde_json::Value::Null));
    }

    #[test]
    fn a_package_json_has_the_fields_that_can_be_converted() {
        let content =
            "\u{feff}{\"a\": 1, \"b\": 1e999, \"\\ud800\": 1, \"c\": [\"\\ud800\"], \"a\": {}}";
        let expected = serde_json::json!({"a": {}});
        assert_eq!(parse_package_json(content), Some(expected));
        assert_eq!(parse_package_json("[1]"), Some(serde_json::Value::Null));
        for content in ["", "{\"a\": 1,}", "{} // c"] {
            assert_eq!(parse_package_json(content), None, "{content}");
        }
    }

    #[test]
    fn only_a_file_that_is_not_valid_has_no_value() {
        for content in [
            "{",
            "{}}",
            "{\"a\": }",
            "// c",
            "[NaN, -Infinity, .5, +1]",
            "{\"a\": 'x'}",
        ] {
            assert_eq!(
                parse(content).is_some(),
                is_valid_jsonc(content),
                "{content}"
            );
        }
    }
}
