use super::*;

fn check(pattern: &str, content: &str, current: Option<&str>, new_version: &str, expected: &str) {
    let engine = RegexVersionFile::new(&CustomVersionFile {
        path: "meta.txt".into(),
        pattern: pattern.into(),
    })
    .unwrap();
    if current.is_some() {
        let without = match pattern {
            "version: (.*?)" | "version: (\\d*?)" | r"(\d*?)" => "partial",
            _ => "ok",
        };
        check(pattern, content, None, new_version, without);
    }
    let result = engine.check_write(content, current, new_version);
    let actual = match result {
        Ok(()) => "ok".to_string(),
        Err(VersionFileError::PartialCapture) => "partial".to_string(),
        Err(VersionFileError::NotAVersion(value)) => format!("not:{value}"),
        Err(error) => panic!("{error}"),
    };
    assert_eq!(
        actual, expected,
        "{pattern} {content} {current:?} {new_version}"
    );
}

#[test]
fn lazy() {
    check(
        "version: (.*?)",
        "version: 1.0.0",
        Some("1.0.0"),
        "1.1.0",
        "partial",
    );
}

#[test]
fn wrong_group() {
    check(
        "(version): (.*)",
        "version: 1.0.0",
        Some("1.0.0"),
        "1.1.0",
        "not:version",
    );
}

#[test]
fn empty_quoted() {
    check(
        "version = \"(.*)\"",
        "version = \"\"",
        Some("1.0.0"),
        "1.1.0",
        "ok",
    );
}

#[test]
fn major_only() {
    check(
        "version: (\\d+)",
        "version: 1.0.0",
        Some("1.0.0"),
        "1.1.0",
        "partial",
    );
}

#[test]
fn keep_rc() {
    check(
        "version: (\\d+\\.\\d+\\.\\d+)",
        "version: 1.0.0-rc.1",
        Some("1.0.0"),
        "1.1.0",
        "ok",
    );
}

#[test]
fn comment() {
    check(
        "version: (.*)",
        "version: 1.0.0 # x",
        Some("1.0.0"),
        "1.1.0",
        "ok",
    );
}

#[test]
fn first() {
    check(
        "v(\\d+\\.\\d+\\.\\d+)",
        "app v1.0.0 and lib v1.0.0",
        Some("1.0.0"),
        "1.1.0",
        "ok",
    );
}

#[test]
fn prefix() {
    check(
        "tag: (v\\d+\\.\\d+\\.\\d+)",
        "tag: v1.0.0",
        Some("1.0.0"),
        "1.1.0",
        "not:v1.0.0",
    );
}

#[test]
fn two_parts() {
    check(
        "version: (\\d+\\.\\d+)",
        "version: 1.0",
        Some("1.0.0"),
        "1.1.0",
        "ok",
    );
}

#[test]
fn empty() {
    check("version=(.*)", "version=", Some("1.0.0"), "1.1.0", "ok");
}

#[test]
fn lazy_digit() {
    check(
        "version: (\\d*?)",
        "version: 1.0.0",
        Some("1.0.0"),
        "1.1.0",
        "partial",
    );
}

#[test]
fn second_two_parts() {
    check(
        "version: (\\d+\\.\\d+)",
        "version: 1.1.0",
        Some("1.1.0"),
        "1.2.0",
        "partial",
    );
}

#[test]
fn first_rc() {
    check(
        "(\\d+\\.\\d+\\.\\d+)",
        "1.0.0",
        Some("1.0.0"),
        "1.1.0-rc.0",
        "ok",
    );
}

#[test]
fn second_rc() {
    check(
        "(\\d+\\.\\d+\\.\\d+)",
        "1.1.0-rc.0",
        Some("1.1.0-rc.0"),
        "1.1.0-rc.1",
        "partial",
    );
}

#[test]
fn already_written() {
    check(
        "(\\d+\\.\\d+\\.\\d+)",
        "1.1.0-rc.1",
        Some("1.1.0-rc.1"),
        "1.1.0-rc.1",
        "ok",
    );
}

#[test]
fn stable_after_rc() {
    check(
        "(\\d+\\.\\d+\\.\\d+)",
        "1.1.0-rc.0",
        Some("1.1.0-rc.0"),
        "1.1.0",
        "partial",
    );
}

#[test]
fn alpine() {
    check(
        "app:(\\d+\\.\\d+\\.\\d+)",
        "app:1.2.3-alpine",
        Some("1.2.3"),
        "1.3.0",
        "ok",
    );
}

#[test]
fn alpine_rc() {
    check(
        "app:(\\d+\\.\\d+\\.\\d+)",
        "app:1.2.3-alpine",
        Some("1.2.3"),
        "1.3.0-rc.0",
        "ok",
    );
}

#[test]
fn anchored() {
    check(
        "^(\\d+\\.\\d+\\.\\d+)$",
        "1.0.0",
        Some("1.0.0"),
        "1.1.0-rc.0",
        "ok",
    );
}

#[test]
fn rust() {
    check(
        "version = \"([0-9.]+)",
        "version = \"1.0.0+rust\"",
        Some("1.0.0"),
        "1.1.0",
        "ok",
    );
}

#[test]
fn dev() {
    check(
        "([0-9.]+)-dev",
        "1.0.0-dev",
        Some("1.0.0-dev"),
        "1.1.0",
        "ok",
    );
}

#[test]
fn no_match() {
    check("(\\d+\\.\\d+\\.\\d+)", "none", Some("1.0.0"), "1.1.0", "ok");
}

#[test]
fn second_place() {
    check(
        "(name): x",
        "name: x\nname: x",
        Some("1.0.0"),
        "1.1.0",
        "ok",
    );
}

#[test]
fn review_suffixes() {
    for (pattern, content) in [
        (r"version-(\d+\.\d+\.\d+)-blue", "version-1.0.0-blue"),
        (r"v(\d+\.\d+\.\d+)\.tar\.gz", "v1.0.0.tar.gz"),
        (r"app-(\d+\.\d+\.\d+)", "app-1.0.0.tar.gz"),
        (r"(\d+\.\d+\.\d+)", "1.0.0."),
        (r"app:(\d+\.\d+)", "app:1.0-alpine"),
        (r"(@VERSION@)", "@VERSION@"),
    ] {
        check(pattern, content, Some("1.0.0"), "1.1.0-rc.0", "ok");
        check(pattern, content, Some("1.0.0"), "1.1.0+build", "ok");
    }
}

#[test]
fn rule_exceptions() {
    check(r"(\d+\.\d+\.\d+)0", "1.0.00", Some("1.0.0"), "1.1.0", "ok");
    check(
        r"(\d+\.\d+\.\d+)",
        "1.1.0-rc.10",
        Some("1.1.0-rc.1"),
        "1.1.0-rc.10",
        "ok",
    );
    check(
        r"(\d+\.\d+\.\d+)",
        "1.1.0-rc.1",
        Some("1.1.0-rc.1"),
        "1.1.0-rc.1",
        "ok",
    );
    check(
        r#""(v?[^"]+)""#,
        r#""v1.0.0""#,
        Some("1.0.0"),
        "1.1.0",
        "ok",
    );
    check(
        r"version: (\d+\.\d+\.\d+)",
        "version: 1.0.0-rc.1",
        Some("1.0.0-rc.1"),
        "2.0.0",
        "partial",
    );
    check(
        r"(\d+\.\d+\.\d+)",
        "0.9.0-rc.1",
        Some("1.0.0"),
        "1.1.0",
        "ok",
    );
}

#[test]
fn pattern_covers_the_rest() {
    for pattern in [
        r"version: (\d+\.\d+)\.\d+",
        r"version: (\d+)\.\d+\.\d+",
        r"version: (\d+\.\d+\.\d)\d",
    ] {
        let content = "version: 1.0.10";
        check(pattern, content, Some("1.0.10"), "1.1.0", "partial");
    }
    let content = "version: 1.0.0\nversion: 1.0.0";
    check(
        "(version): (.*)",
        content,
        Some("1.0.0"),
        "1.1.0",
        "not:version",
    );
}

#[test]
fn second_suffix_releases() {
    for (pattern, content, expected) in [
        (
            r"version-(\d+\.\d+\.\d+)-blue",
            "version-1.1.0-rc.0-blue",
            "ok",
        ),
        (r"v(\d+\.\d+\.\d+)\.tar\.gz", "v1.1.0-rc.0.tar.gz", "ok"),
        (r"app-(\d+\.\d+\.\d+)", "app-1.1.0-rc.0.tar.gz", "partial"),
        (r"(\d+\.\d+\.\d+)", "1.1.0-rc.0.", "partial"),
        (r"app:(\d+\.\d+\.\d+)", "app:1.1.0-rc.0-alpine", "partial"),
        (r"app:(\d+\.\d+)", "app:1.1.0-rc.0-alpine", "partial"),
        (r"(@VERSION@)", "1.1.0-rc.0", "ok"),
    ] {
        check(pattern, content, Some("1.1.0-rc.0"), "1.1.0-rc.1", expected);
    }
    check(
        r"app:(\d+\.\d+)",
        "app:1.1.0-alpine",
        Some("1.1.0"),
        "1.2.0",
        "partial",
    );
}

#[test]
fn digit_groups_and_build_suffix() {
    check(r"(\d+)", "1.0.0", Some("1.0.0"), "1.1.0", "partial");
    check(r"(\d*?)", "1.0.0", Some("1.0.0"), "1.1.0", "partial");
    check(
        r"version-(\d+\.\d+\.\d+)-blue",
        "version-1.0.0-blue",
        Some("1.0.0"),
        "1.1.0+build",
        "ok",
    );
}

#[test]
fn group_starts_inside_the_current_version() {
    for pattern in [
        r"version: 1\.0\.(\d+)",
        r"\d+\.\d+\.(\d+)",
        r"1\.(\d+)\.0",
        r"\d+\.(.*)",
    ] {
        let content = "version: 1.0.0";
        check(pattern, content, Some("1.0.0"), "1.1.0", "partial");
        check(pattern, content, None, "1.1.0", "ok");
    }
    check(r"1\.0\.(\d+)", "1.0.0.", Some("1.0.0"), "1.1.0", "partial");
}

#[test]
fn group_is_not_a_part_of_the_current_version() {
    for (pattern, content, current) in [
        (r"1:(\d+\.\d+\.\d+)", "1:1.0.0", "1.0.0"),
        (r"1\.0\.0 (\d+\.\d+\.\d+)", "1.0.0 0.9.0", "1.0.0"),
        // The current version also starts at the group.
        (r"\d\.(\d\.\d\.\d)", "1.1.1.1", "1.1.1"),
        // A longer number contains the current version.
        (r"el1\.(\d+\.\d+\.\d+)", "el1.1.0.9", "1.1.0"),
        (r"el1\.(\d+\.\d+\.\d+)", "el1.1.01.9", "1.1.0"),
    ] {
        check(pattern, content, Some(current), "1.2.0", "ok");
    }
}

#[test]
fn only_the_match_is_searched_for_the_current_version() {
    for content in ["@VERSION@ since 1.0.0", "since 1.0.0 @VERSION@"] {
        check("(@VERSION@)", content, Some("1.0.0"), "1.1.0", "ok");
    }
}
