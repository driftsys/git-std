use super::problems_of;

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
