use super::check::{Key, Kind, Problem, ROOT, problems};

fn problems_of(content: &str) -> Vec<String> {
    let table = content.parse().expect("valid TOML");
    problems(&table).iter().map(Problem::to_string).collect()
}

/// A value that the kind refuses: no kind accepts every type.
fn refused_value(kind: &Kind) -> &'static str {
    match kind {
        Kind::Text | Kind::TextList | Kind::Scopes | Kind::Scheme => "5",
        Kind::Flag | Kind::TextTable | Kind::Table(_) | Kind::Entries(..) => "\"yes\"",
    }
}

/// A content with the wrong type for each key of `keys`, which `open` nests
/// in its table, and the path of the key.
fn wrong_types(keys: &[Key], open: &dyn Fn(&str) -> String, prefix: &str) -> Vec<(String, String)> {
    let mut cases = Vec::new();
    for (name, kind) in keys {
        let key = if *name == "$schema" {
            "\"$schema\""
        } else {
            name
        };
        let path = format!("{prefix}{name}");
        cases.push((
            open(&format!("{key} = {}", refused_value(kind))),
            path.clone(),
        ));
        match kind {
            Kind::Table(nested) => {
                let nest = |line: &str| open(&format!("{key} = {{ {line} }}"));
                cases.extend(wrong_types(nested, &nest, &format!("{path}.")));
            }
            Kind::Entries(nested, _) => {
                let nest = |line: &str| open(&format!("{key} = [{{ {line} }}]"));
                cases.extend(wrong_types(nested, &nest, &format!("{path}[1].")));
            }
            _ => {}
        }
    }
    cases
}

#[test]
fn every_key_refuses_a_value_of_another_type() {
    let cases = wrong_types(ROOT, &str::to_owned, "");
    // 13 root keys, 4 of versioning, 4 of changelog, 2 of a version file, and
    // 5 of a package with its 2 of a version file and 4 of a changelog.
    assert_eq!(cases.len(), 34);
    for (content, path) in cases {
        let found = problems_of(&content);
        let expected = format!("{path} must be ");
        assert!(
            found.iter().any(|problem| problem.starts_with(&expected)),
            "{content}: {found:?}"
        );
    }
}

#[test]
fn a_type_problem_gives_the_expected_and_the_found_type() {
    assert_eq!(
        problems_of("strict = \"yes\""),
        ["strict must be a boolean, found the string \"yes\""]
    );
    assert_eq!(
        problems_of("[versioning]\ntag_prefix = 5"),
        ["versioning.tag_prefix must be a string, found an integer"]
    );
    assert_eq!(
        problems_of("types = \"feat\""),
        ["types must be a list of strings, found the string \"feat\""]
    );
    assert_eq!(
        problems_of("version_files = [1]"),
        ["version_files[1] must be a table, found an integer"]
    );
    assert_eq!(
        problems_of("versioning = 1"),
        ["versioning must be a table, found an integer"]
    );
    assert_eq!(
        problems_of("packages = 1"),
        ["packages must be a list of tables, found an integer"]
    );
    for (value, found) in [
        ("1.5", "a float"),
        ("1979-05-27", "a date or time"),
        ("[]", "a list"),
        ("{}", "a table"),
        ("true", "a boolean"),
    ] {
        assert_eq!(
            problems_of(&format!("release_branch = {value}")),
            [format!("release_branch must be a string, found {found}")]
        );
    }
}

#[test]
fn a_string_that_the_key_does_not_permit_is_a_problem() {
    assert_eq!(
        problems_of("scheme = \"foo\""),
        ["scheme must be \"semver\", \"calver\" or \"patch\", found the string \"foo\""]
    );
    assert_eq!(
        problems_of("scopes = \"all\""),
        ["scopes must be \"auto\" or a list of strings, found the string \"all\""]
    );
    assert_eq!(
        problems_of("[[packages]]\nname = \"a\"\npath = \"a\"\nscheme = \"foo\"").len(),
        1
    );
}

#[test]
fn a_list_element_that_is_not_a_string_is_a_problem() {
    assert_eq!(
        problems_of("types = [\"feat\", 2]"),
        ["types[2] must be a string, found an integer"]
    );
    assert_eq!(
        problems_of("scopes = [true]"),
        ["scopes[1] must be a string, found a boolean"]
    );
    assert_eq!(
        problems_of("[changelog.sections]\nfeat = 1"),
        ["changelog.sections.feat must be a string, found an integer"]
    );
}

#[test]
fn an_entry_without_a_required_key_is_a_problem() {
    assert_eq!(
        problems_of("[[version_files]]\npath = \"a\"\n[[version_files]]\nregex = \"b\""),
        [
            "version_files[1].regex is required",
            "version_files[2].path is required"
        ]
    );
    assert_eq!(
        problems_of("[[packages]]\n"),
        [
            "packages[1].name is required",
            "packages[1].path is required"
        ]
    );
    assert_eq!(
        problems_of("[[packages]]\nname = \"a\"\npath = \"a\"\nversion_files = [{}]").len(),
        2
    );
}

#[test]
fn an_unknown_key_is_named_by_its_path_with_the_version() {
    let version = env!("CARGO_PKG_VERSION");
    let content = "tag_prefx = 1\n[versioning]\ntag_prefx = 1\n[changelog]\ntitel = 1\n\
                   [[version_files]]\npath = \"a\"\nregex = \"b\"\npaht = 1\n\
                   [[packages]]\nname = \"a\"\npath = \"a\"\nnmae = 1\n\
                   [packages.changelog]\ntitel = 1\n\
                   [[packages.version_files]]\npath = \"a\"\nregex = \"b\"\npaht = 1\n";
    let table = content.parse().unwrap();
    let paths = [
        "tag_prefx",
        "versioning.tag_prefx",
        "changelog.titel",
        "version_files[1].paht",
        "packages[1].nmae",
        "packages[1].changelog.titel",
        "packages[1].version_files[1].paht",
    ];
    let found = problems(&table);
    assert_eq!(
        found,
        paths.map(|path| Problem::UnknownKey(path.to_owned()))
    );
    assert_eq!(
        found[0].to_string(),
        format!("unknown key tag_prefx (git-std {version} does not use it)")
    );
}

const NO_EFFECT: &str = "versioning.scheme has no effect, because git-std reads scheme only at \
                         the top of the file and in [[packages]] (older versions of \
                         git-std wrote this key with bump --stable): ";

#[test]
fn the_scheme_key_of_versioning_has_its_own_problem() {
    let advice = "move scheme = \"patch\" to the top of the file";
    assert_eq!(
        problems_of("[versioning]\nscheme = \"patch\""),
        [format!("{NO_EFFECT}{advice}")]
    );
}

/// git-std 0.13.0 writes `scheme` at the top and keeps the key of the table.
#[test]
fn with_a_scheme_at_the_top_the_advice_is_to_delete_the_key_of_versioning() {
    for top_value in ["patch", "semver", "calver"] {
        for table_value in ["\"patch\"", "\"semver\"", "5"] {
            let content = format!("scheme = \"{top_value}\"\n[versioning]\nscheme = {table_value}");
            let advice = "delete it, the scheme at the top of the file applies";
            assert_eq!(problems_of(&content), [format!("{NO_EFFECT}{advice}")]);
        }
    }
}

/// A value that is not permitted does not apply.
#[test]
fn with_a_wrong_scheme_at_the_top_the_advice_is_to_correct_it_too() {
    for top_value in ["\"foo\"", "5"] {
        for table_value in ["\"patch\"", "\"semver\"", "5"] {
            let content = format!("scheme = {top_value}\n[versioning]\nscheme = {table_value}");
            let found = problems_of(&content);
            assert_eq!(found.len(), 2, "{found:?}");
            assert!(found[0].starts_with("scheme must be "), "{found:?}");
            let advice = "delete it, and correct scheme at the top of the file";
            assert_eq!(found[1], format!("{NO_EFFECT}{advice}"));
            assert!(!found.iter().any(|p| p.contains("applies")), "{found:?}");
        }
    }
    let found = problems_of("scheme = \"foo\"\n[versioning]\nscheme = \"patch\"");
    assert_eq!(
        found[0],
        "scheme must be \"semver\", \"calver\" or \"patch\", found the string \"foo\""
    );
}

/// Older versions did not write these values, or no scheme permits them.
#[test]
fn a_value_other_than_patch_is_not_moved_to_the_top() {
    for table_value in ["\"semver\"", "\"foo\"", "5"] {
        let found = problems_of(&format!("[versioning]\nscheme = {table_value}"));
        let advice = "delete it, or set scheme at the top of the file";
        assert_eq!(found, [format!("{NO_EFFECT}{advice}")]);
    }
}

#[test]
fn the_scheme_key_is_special_only_in_versioning() {
    // Only in this table: in another table, it is an ordinary unknown key.
    let found = problems_of("[changelog]\nscheme = \"patch\"");
    assert!(
        found[0].starts_with("unknown key changelog.scheme "),
        "{found:?}"
    );
}

#[test]
fn control_characters_are_escaped_and_an_odd_key_is_in_quotes() {
    let content = "\"\" = 1\n\"a\\nb\" = 1\n\"a.b\" = 1\nstrict = \"\\u001b[31m\\n\"\n";
    let found = problems_of(content);
    assert!(found[0].starts_with("unknown key \"\" ("), "{found:?}");
    assert!(found[1].starts_with("unknown key \"a\\nb\" ("), "{found:?}");
    assert!(found[2].starts_with("unknown key \"a.b\" ("), "{found:?}");
    assert_eq!(
        found[3],
        "strict must be a boolean, found the string \"\\u{1b}[31m\\n\""
    );
    let found = problems_of("[changelog.sections]\n\"a b\" = 1");
    assert!(
        found[0].starts_with("changelog.sections.\"a b\" must"),
        "{found:?}"
    );
}

#[test]
fn any_key_is_permitted_in_the_sections_of_a_changelog() {
    assert!(problems_of("[changelog.sections]\nanything = \"Any\"").is_empty());
}

#[test]
fn problems_come_in_the_order_of_the_file() {
    let found = problems_of("strict = 1\nzzz = 1\nmonorepo = 1\n");
    assert!(found[0].starts_with("strict"), "{found:?}");
    assert!(found[1].starts_with("unknown key zzz"), "{found:?}");
    assert!(found[2].starts_with("monorepo"), "{found:?}");
}

#[test]
fn the_calver_format_is_checked_only_with_the_scheme_calver_at_the_root() {
    let versioning = "[versioning]\ncalver_format = \"YYYY.INVALID\"\n";
    let found = problems_of(&format!("scheme = \"calver\"\n{versioning}"));
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("versioning.calver_format \"YYYY.INVALID\""));
    assert!(problems_of(versioning).is_empty());

    // The problem of the format comes after the other problems of the file.
    let content = format!("scheme = \"calver\"\n{versioning}[changelog]\ntitle = 1\n");
    let found = problems_of(&content);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found[0].starts_with("changelog.title "), "{found:?}");
    assert!(
        found[1].starts_with("versioning.calver_format "),
        "{found:?}"
    );

    let escape = "scheme = \"calver\"\n[versioning]\ncalver_format = \"YYYY.\\u001b[31m\"\n";
    let found = problems_of(escape);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(!found[0].contains('\u{1b}'), "{found:?}");
    assert!(problems_of(&format!("scheme = \"semver\"\n{versioning}")).is_empty());
}

/// The text of the error has the escapes of the quoted format before it: control
/// characters, `"` and `\` are escaped, an apostrophe is not.
#[test]
fn the_calver_message_does_not_escape_an_apostrophe() {
    let found =
        problems_of("scheme = \"calver\"\n[versioning]\ncalver_format = \"YYYY.it's.PATCH\"\n");
    assert_eq!(
        found,
        [
            "versioning.calver_format \"YYYY.it's.PATCH\" cannot be used: \
          unknown calver format token: it's.PATCH"
        ]
    );

    let content = "scheme = \"calver\"\n[versioning]\n\
                   calver_format = \"YYYY.it's\\\"x\\ty\\\\z.PATCH\"\n";
    assert_eq!(
        problems_of(content),
        [
            r#"versioning.calver_format "YYYY.it's\"x\ty\\z.PATCH" cannot be used: unknown calver format token: it's\"x\ty\\z.PATCH"#
        ]
    );
}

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
