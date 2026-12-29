mod reference;
mod versioning;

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
