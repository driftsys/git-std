use super::{Key, Kind, ROOT, problems_of};

/// The file in the repository, from the directory of this crate.
fn repository_file(path: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The object `schema` permits exactly the keys `keys`, at every level.
fn assert_same_keys(schema: &serde_json::Value, keys: &[Key], path: &str) {
    assert_eq!(schema["additionalProperties"], false, "{path}");
    let mut in_schema: Vec<_> = schema["properties"].as_object().unwrap().keys().collect();
    let mut in_check: Vec<_> = keys.iter().map(|(name, _)| name).collect();
    in_schema.sort();
    in_check.sort();
    assert_eq!(in_schema, in_check, "{path}");
    for (name, kind) in keys {
        let property = &schema["properties"][name];
        let path = format!("{path}{name}.");
        match kind {
            Kind::Table(nested) => assert_same_keys(property, nested, &path),
            Kind::Entries(nested, required) => {
                assert_same_keys(&property["items"], nested, &path);
                assert_eq!(
                    property["items"]["required"],
                    serde_json::json!(required),
                    "{path}"
                );
            }
            _ => {}
        }
    }
}

#[test]
fn the_json_schema_permits_the_same_keys() {
    let schema = repository_file("schemas/v1/git-std.schema.json");
    assert_same_keys(&serde_json::from_str(&schema).unwrap(), ROOT, "");
}

#[test]
fn every_configuration_in_the_documents_is_accepted() {
    // Every `toml` block of these documents is a `.git-std.toml`.
    for document in [
        "crates/git-std/README.md",
        "docs/CONFIG.md",
        "docs/SPEC.md",
        "docs/recipes.md",
    ] {
        let text = repository_file(document);
        let mut count = 0;
        let mut block: Option<String> = None;
        for (number, line) in text.lines().enumerate() {
            let line = line.trim_start();
            match &mut block {
                None if line.starts_with("```toml") => block = Some(String::new()),
                None => {}
                Some(content) if line.starts_with("```") => {
                    assert_eq!(problems_of(content), [""; 0], "{document}:{number}");
                    count += 1;
                    block = None;
                }
                Some(content) => {
                    content.push_str(line);
                    content.push('\n');
                }
            }
        }
        assert!(count > 0, "{document} has no configuration");
    }
}

#[test]
fn the_configuration_of_this_repository_is_accepted() {
    assert_eq!(problems_of(&repository_file(".git-std.toml")), [""; 0]);
}

/// The documents that name calver formats.
const WITH_CALVER_FORMATS: [&str; 3] = ["docs/CONFIG.md", "docs/SPEC.md", "docs/recipes.md"];

/// A format in a document that the parser does not know stops every command of a
/// project that copies it.
#[test]
fn documented_calver_formats_are_valid() {
    let is_format = |text: &&str| {
        let has_only_format_characters = text
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '.');
        has_only_format_characters && text.contains('.') && text.starts_with('Y')
    };
    for name in WITH_CALVER_FORMATS {
        let document = repository_file(name);
        // The texts with an odd position are between two backticks.
        let in_backticks = document.split('`').skip(1).step_by(2);
        let formats: Vec<&str> = in_backticks.filter(is_format).collect();
        assert!(formats.len() >= 3, "{name}: {formats:?}");
        for format in formats {
            let checked = standard_version::calver::validate_format(format);
            assert!(checked.is_ok(), "{name}: {format}: {checked:?}");
        }
    }
}

/// No version of git-std could use this token.
#[test]
fn documents_do_not_name_the_token_dp() {
    let schema = ["schemas/v1/git-std.schema.json"];
    for name in WITH_CALVER_FORMATS.into_iter().chain(schema) {
        let document = repository_file(name);
        let is_part_of_a_word = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric());
        let is_token = |(at, _): &(usize, &str)| {
            !is_part_of_a_word(document[..*at].chars().next_back())
                && !is_part_of_a_word(document[at + 2..].chars().next())
        };
        let found = document.match_indices("DP").filter(is_token).count();
        assert_eq!(found, 0, "{name}");
    }
}
