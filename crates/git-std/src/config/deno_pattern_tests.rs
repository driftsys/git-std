//! The packages that the `workspace` list of a `deno.json` gives.

use std::path::Path;

use super::workspace::discover_packages;

/// A project with the members `a`, `a/sub`, `b`, `nested/c`, `web` and `x` in `mods`, some
/// directories that `mods/*` does not give, and `packages/scanned`, which only the scan for
/// version files finds.
fn project(manifest: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (path, content) in [
        ("deno.json", manifest),
        ("mods/a/deno.json", r#"{"name": "a"}"#),
        ("mods/a/sub/deno.json", r#"{"name": "sub"}"#),
        ("mods/b/deno.jsonc", r#"{"name": "@scope/b"}"#),
        ("mods/nested/c/deno.json", "{}"),
        ("mods/web/package.json", r#"{"name": "@scope/web"}"#),
        ("mods/docs/README.md", ""),
        // A directory with the name of a manifest.
        ("mods/odd/deno.json/file", ""),
        ("mods/.hid/deno.json", r#"{"name": "hid"}"#),
        ("mods/node_modules/m/deno.json", r#"{"name": "m"}"#),
        ("mods/x/deno.json", r#"{"name": "x"}"#),
        ("vendor/x/deno.json", r#"{"name": "vendored"}"#),
        ("packages/scanned/deno.json", r#"{"name": "scanned"}"#),
    ] {
        write(dir.path(), path, content);
    }
    dir
}

fn write(root: &Path, path: &str, content: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

/// Each package as `<name> <path>`.
fn packages(root: &Path) -> Vec<String> {
    let packages = discover_packages(root).into_iter();
    packages
        .map(|package| format!("{} {}", package.name, package.path.replace('\\', "/")))
        .collect()
}

/// Check the packages of each list, and report all lists that differ.
fn check(cases: &[(&str, &[&str])]) {
    let mut differences = String::new();
    for (entries, expected) in cases {
        let project = project(&format!("{{\"workspace\": {entries}}}"));
        let found = packages(project.path());
        if found != *expected {
            differences += &format!("\n{entries}: {found:?} instead of {expected:?}");
        }
    }
    assert!(differences.is_empty(), "{differences}");
}

const A: &str = "a mods/a";
const SUB: &str = "sub mods/a/sub";
const B: &str = "@scope/b mods/b";
const C: &str = "c mods/nested/c";
const WEB: &str = "web mods/web";
const X: &str = "x mods/x";

#[test]
fn a_pattern_gives_each_matching_directory_with_a_manifest() {
    check(&[
        (r#"["mods/*"]"#, &[A, B, WEB, X]),
        (r#"["./mods/*/"]"#, &[A, B, WEB, X]),
        (r#"{"members": ["mods/*"]}"#, &[A, B, WEB, X]),
        (r#"["mods/a", "mods/*"]"#, &[A, B, WEB, X]),
        (r#"["mods/?"]"#, &[A, B, X]),
        (r#"["mods/A*"]"#, &[A]),
        (r#"["mods/*/*"]"#, &[SUB, C]),
        (r#"["mods/**"]"#, &[A, SUB, B, C, WEB, X]),
        (r#"["mods/**/c"]"#, &[C]),
        (r#"["mods/.*"]"#, &["hid mods/.hid"]),
        (r#"["mods/node_modules/*"]"#, &["m mods/node_modules/m"]),
    ]);
}

#[test]
fn an_exclusion_removes_directories_that_patterns_give() {
    check(&[
        (r#"["mods/*", "!mods/a"]"#, &[B, WEB, X]),
        (r#"["!mods/a", "mods/*"]"#, &[B, WEB, X]),
        (r#"["mods/*", "!./mods/x/../a/"]"#, &[B, WEB, X]),
        (r#"["mods/*", "!mods/A"]"#, &[A, B, WEB, X]),
        (r#"["mods/*", "!mods/B*"]"#, &[A, WEB, X]),
        (r#"["mods/**", "!mods/a"]"#, &[SUB, B, C, WEB, X]),
        (r#"["mods/**", "!mods/a/**"]"#, &[B, C, WEB, X]),
        (r#"["mods/a", "!mods/a"]"#, &[A]),
    ]);
}

/// The scan for version files is not used for a list with an entry.
#[test]
fn a_list_can_give_no_package() {
    check(&[
        (r#"["other/*"]"#, &[]),
        (r#"["!mods/a"]"#, &[]),
        (r#"["mods/a**"]"#, &[]),
        (r#"["mods/[ab]*"]"#, &[]),
        (r#"["mods/../mods/*"]"#, &[]),
        (r#"["mods/docs*"]"#, &[]),
    ]);
}

/// This guards what does not depend on patterns.
#[test]
fn paths_and_an_empty_list_stay_as_they_are() {
    check(&[
        (r#"["mods/docs"]"#, &["docs mods/docs"]),
        (r#"["mods/web"]"#, &[WEB]),
        ("[]", &["scanned packages/scanned"]),
        (r#"["mods/a", "./mods/a"]"#, &[A]),
        // An entry that is not a string.
        (r#"["mods/a", 1]"#, &["scanned packages/scanned"]),
    ]);
}

#[test]
fn deno_json_decides_over_deno_jsonc() {
    let project = project(r#"{"workspace": ["mods/a"]}"#);
    let other = r#"{"name": "other", "workspace": ["mods/b"]}"#;
    write(project.path(), "deno.jsonc", other);
    write(project.path(), "mods/a/deno.jsonc", other);
    assert_eq!(packages(project.path()), [A]);
}

#[test]
fn the_vendor_directory_of_deno_has_no_members() {
    for (vendor, expected) in [
        (true, &[X][..]),
        (false, &["x mods/x", "vendored vendor/x"]),
    ] {
        let manifest = format!("{{\"vendor\": {vendor}, \"workspace\": [\"*/x\"]}}");
        assert_eq!(packages(project(&manifest).path()), expected, "{vendor}");
    }
    // Only the one in the root.
    let project = project(r#"{"vendor": true, "workspace": ["mods/v*"]}"#);
    write(project.path(), "mods/vendor/deno.json", "{}");
    assert_eq!(packages(project.path()), ["vendor mods/vendor"]);
}

#[cfg(unix)]
#[test]
fn a_pattern_does_not_follow_a_link_to_a_directory() {
    let project = project(r#"{"workspace": ["mods/l*", "mods/s*"]}"#);
    let mods = project.path().join("mods");
    std::os::unix::fs::symlink("a", mods.join("link")).unwrap();
    std::fs::create_dir(mods.join("shared")).unwrap();
    std::os::unix::fs::symlink("../a/deno.json", mods.join("shared/deno.json")).unwrap();

    assert_eq!(packages(project.path()), ["a mods/shared"]);
}

#[test]
fn missing_paths_and_files_are_ignored() {
    check(&[
        (r#"["mods/gone", "mods/a"]"#, &[A]),
        (r#"["mods/gone"]"#, &[]),
        (r#"["./mods/gone/", "mods/web"]"#, &[WEB]),
        (r#"["mods/docs/README.md", "mods/a"]"#, &[A]),
    ]);
}
