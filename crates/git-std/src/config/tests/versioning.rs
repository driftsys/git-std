use super::*;

#[test]
fn version_files_parsed() {
    let config = parse_config(
        r#"
[[version_files]]
path = "pom.xml"
regex = '<version>([^<]+)</version>'

[[version_files]]
path = "Chart.yaml"
regex = 'version:\s*(.+)'
"#,
    );
    assert_eq!(config.version_files.len(), 2);
    assert_eq!(config.version_files[0].path, "pom.xml");
    assert_eq!(config.version_files[0].regex, "<version>([^<]+)</version>");
    assert_eq!(config.version_files[1].path, "Chart.yaml");
}

#[test]
fn version_files_default_empty() {
    let config = parse_config(r#"types = ["feat"]"#);
    assert!(config.version_files.is_empty());
}

#[test]
fn scheme_defaults_to_semver() {
    let config = parse_config(r#"types = ["feat"]"#);
    assert_eq!(config.scheme, Scheme::Semver);
}

#[test]
fn scheme_calver_parsed() {
    let config = parse_config("scheme = \"calver\"\n");
    assert_eq!(config.scheme, Scheme::Calver);
}

#[test]
fn scheme_patch_parsed() {
    let config = parse_config("scheme = \"patch\"\n");
    assert_eq!(config.scheme, Scheme::Patch);
}

#[test]
fn scheme_unknown_is_refused() {
    let problems = strict("scheme = \"unknown\"\n").unwrap_err();
    assert!(problems.starts_with("scheme must be "), "{problems}");
}

#[test]
fn calver_format_default() {
    let config = parse_config(r#"types = ["feat"]"#);
    assert_eq!(
        config.versioning.calver_format,
        standard_version::calver::DEFAULT_FORMAT
    );
}

#[test]
fn calver_format_custom() {
    let config = parse_config(
        r#"
[versioning]
calver_format = "YYYY.0M.PATCH"
"#,
    );
    assert_eq!(config.versioning.calver_format, "YYYY.0M.PATCH");
}

#[test]
fn calver_format_valid_no_fallback() {
    let config = parse_config(
        r#"
scheme = "calver"

[versioning]
calver_format = "YYYY.0M.PATCH"
"#,
    );
    assert_eq!(config.scheme, Scheme::Calver);
    assert_eq!(config.versioning.calver_format, "YYYY.0M.PATCH");
}

#[test]
fn calver_format_invalid_is_refused() {
    let content = "scheme = \"calver\"\n\n[versioning]\ncalver_format = \"YYYY.INVALID\"\n";
    let problems = strict(content).unwrap_err();
    assert!(
        problems.starts_with("versioning.calver_format "),
        "{problems}"
    );
}

#[test]
fn calver_format_yy_0m_patch() {
    let fmt = "YY.0M.PATCH";
    assert!(standard_version::calver::validate_format(fmt).is_ok());
    let config = parse_config(&format!("[versioning]\ncalver_format = \"{fmt}\"\n"));
    assert_eq!(config.versioning.calver_format, fmt);
}

#[test]
fn calver_format_yyyy_ww_patch() {
    let fmt = "YYYY.WW.PATCH";
    assert!(standard_version::calver::validate_format(fmt).is_ok());
    let config = parse_config(&format!("[versioning]\ncalver_format = \"{fmt}\"\n"));
    assert_eq!(config.versioning.calver_format, fmt);
}

#[test]
fn calver_tokens_yy() {
    assert!(standard_version::calver::validate_format("YY.PATCH").is_ok());
}

#[test]
fn calver_tokens_0m() {
    assert!(standard_version::calver::validate_format("YYYY.0M.PATCH").is_ok());
}

#[test]
fn calver_tokens_dd() {
    assert!(standard_version::calver::validate_format("YYYY.MM.DD.PATCH").is_ok());
}

#[test]
fn calver_tokens_ww() {
    assert!(standard_version::calver::validate_format("YY.WW.PATCH").is_ok());
}

#[test]
fn version_files_with_regex_pattern() {
    let config = parse_config(
        r#"
[[version_files]]
path = "build.gradle"
regex = 'version\s*=\s*"([^"]+)"'

[[version_files]]
path = "setup.py"
regex = 'version="([^"]+)"'
"#,
    );
    assert_eq!(config.version_files.len(), 2);
    assert_eq!(config.version_files[0].path, "build.gradle");
    assert!(config.version_files[0].regex.contains("version"));
    assert_eq!(config.version_files[1].path, "setup.py");
}

#[test]
fn version_files_missing_path_refused() {
    let content = "[[version_files]]\nregex = 'version=\"([^\"]+)\"'\n";
    let problems = strict(content).unwrap_err();
    assert_eq!(problems, "version_files[1].path is required");
}

#[test]
fn scheme_semver_explicit() {
    let config = parse_config("scheme = \"semver\"\n");
    assert_eq!(config.scheme, Scheme::Semver);
}

#[test]
fn non_calver_scheme_ignores_invalid_format() {
    let config = parse_config(
        r#"
scheme = "semver"

[versioning]
calver_format = "YYYY.INVALID"
"#,
    );
    assert_eq!(config.scheme, Scheme::Semver);
    // Invalid format is kept as-is because scheme is not calver.
    assert_eq!(config.versioning.calver_format, "YYYY.INVALID");
}
