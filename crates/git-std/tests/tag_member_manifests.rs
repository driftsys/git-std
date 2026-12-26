//! Manifests of other ecosystems in a Cargo workspace member, for example of napi,
//! wasm-pack or maturin. If the member is not a package of the monorepo and not the root,
//! no bump writes them without an entry in `version_files`.

mod release_support;
mod tag_support;
use release_support::*;
use tag_support::*;

const SHARED: &str = "[workspace.package]\nversion='1.0.0'\n[workspace]\n";
const ROOT_PACKAGE: &str = "[package]\nname='root'\nversion='1.0.0'\n";
const INHERITED: &str = "[package]\nname='m'\nversion.workspace=true\n";
const PINNED: &str = "[package]\nname='m'\nversion='1.0.0'\n";
const STALE: &str = "{\"version\": \"1.0.0\"}\n";

fn content(root: &std::path::Path, name: &str) -> String {
    std::fs::read_to_string(root.join(name)).unwrap()
}

#[test]
fn a_manifest_of_a_member_that_the_bump_does_not_write_is_not_checked() {
    let root = format!("{SHARED}members=['m']\n");
    for (name, manifest) in [
        ("package.json", STALE),
        ("package.json", "\u{feff}{\"version\": \"1.0.0\"}\n"),
        ("package.json", "{\"version\": \"1.0.0\",}\n"),
        ("package.json", "{\"version\": 1}\n"),
        ("pyproject.toml", "[project]\nversion = '1.0.0'\n"),
        ("pyproject.toml", "[project\n"),
        ("project.toml", "version = '1.0.0'\n"),
        ("project.json", STALE),
        ("deno.json", STALE),
        ("deno.jsonc", STALE),
        ("pubspec.yaml", "version: 1.0.0\n"),
        ("project.yaml", "version: '1.0.0'\n"),
        ("gradle.properties", "VERSION_NAME=1.0.0\n"),
    ] {
        let path = format!("m/{name}");
        let files = [
            ("Cargo.toml", &*root),
            ("m/Cargo.toml", INHERITED),
            ("m/src/lib.rs", ""),
            (&path, manifest),
        ];
        let r = project("", &files);
        bump(r.path(), &[]);

        let output = tag(r.path(), &["HEAD", "--dry-run"]);

        assert!(output.status.success(), "{path} {manifest}: {output:?}");
        assert_eq!(content(r.path(), &path), manifest);
    }
}

#[test]
fn the_other_version_sources_of_the_workspace_are_still_checked() {
    let with_root = format!("{ROOT_PACKAGE}{SHARED}members=['.', 'm']\n");
    for root in [&format!("{SHARED}members=['m']\n"), &with_root] {
        for member in [INHERITED, PINNED] {
            let files = [
                ("Cargo.toml", &**root),
                ("src/lib.rs", ""),
                ("deno.json", STALE),
                ("m/Cargo.toml", member),
                ("m/src/lib.rs", ""),
                ("m/package.json", STALE),
            ];
            let r = project("", &files);

            assert_bump_is_accepted(r.path(), &[]);

            assert_mismatch(r.path(), "Cargo.toml", root);
            assert_mismatch(r.path(), "deno.json", STALE);
            if member == PINNED {
                assert_mismatch(r.path(), "m/Cargo.toml", member);
            }
        }
    }
}

#[test]
fn an_entry_for_a_manifest_of_a_member_is_written_and_checked() {
    let config = "version_files=[{path='m/package.json', regex='\"version\": \"([^\"]+)\"'}]\n";
    let root = format!("{SHARED}members=['m']\n");
    for manifest in [STALE, "{\"version\": \"1.0.0\",}\n"] {
        let files = [
            ("Cargo.toml", &*root),
            ("m/Cargo.toml", INHERITED),
            ("m/src/lib.rs", ""),
            ("m/package.json", manifest),
        ];
        let r = project(config, &files);

        assert_bump_is_accepted(r.path(), &[]);

        let written = manifest.replace("1.0.0", "1.1.0");
        assert_eq!(content(r.path(), "m/package.json"), written);
        assert_mismatch(r.path(), "m/package.json", manifest);
    }
}

#[test]
fn the_manifests_of_a_member_that_is_a_package_are_written_and_checked() {
    let config = "monorepo=true\n[[packages]]\nname='m'\npath='m'\n";
    let root = "[workspace]\nmembers=['m']\n";
    let files = [
        ("Cargo.toml", root),
        ("m/Cargo.toml", PINNED),
        ("m/src/lib.rs", ""),
        ("m/deno.json", STALE),
    ];
    let r = project(config, &files);
    git(r.path(), &["tag", "m@1.0.0"]);
    write(r.path(), "m/new", "new\n");
    commit_all(r.path(), "feat: add");

    assert_bump_is_accepted(r.path(), &[]);

    assert_eq!(
        content(r.path(), "m/deno.json"),
        STALE.replace("1.0.0", "1.1.0")
    );
    assert_mismatch(r.path(), "m/deno.json", STALE);
    assert_mismatch(r.path(), "m/Cargo.toml", PINNED);
}

const JSON_REGEX: &str = r#""version":\s*"([^"]+)""#;
const SCRIPT: &str = "{\"scripts\": {\"version\": \"napi version\"},\n\"version\": \"1.0.0\"}\n";

/// A release by a bump with an entry for `path`, in a workspace with the crate `m` and
/// its other manifest `name`.
fn bumped(path: &str, regex: &str, member: &str, name: &str, manifest: &str) -> tempfile::TempDir {
    let config = format!("[[version_files]]\npath='{path}'\nregex='''{regex}'''\n");
    let root = format!("{SHARED}members=['m']\n");
    let name = format!("m/{name}");
    let files = [
        ("Cargo.toml", &*root),
        ("m/Cargo.toml", member),
        ("m/src/lib.rs", ""),
        (&name, manifest),
    ];
    let r = project(&config, &files);
    bump(r.path(), &[]);
    r
}

/// The bump writes the first match, which is another field.
#[test]
fn a_manifest_that_keeps_its_version_because_an_entry_finds_another_field_is_refused() {
    let private = "[package]\nname='m'\nversion='0.2.0'\npublish=false\n";
    let trailing_comma = SCRIPT.replace("\"}\n", "\",}\n");
    let toml_regex = "version = \"(.*)\"";
    let python = "[tool.x]\nmin-version = \"1.0.0\"\n[project]\nversion = \"1.0.0\"\n";
    let project_toml = "min-version = \"1.0.0\"\nversion = \"1.0.0\"\n";
    let yaml = "sdk_version: 1.0.0\nversion: 1.0.0\n";
    let gradle = "MIN_VERSION_NAME=1.0.0\nVERSION_NAME=1.0.0\n";
    for (path, regex, member, name, manifest) in [
        (
            "m/package.json",
            JSON_REGEX,
            INHERITED,
            "package.json",
            SCRIPT,
        ),
        ("*/package.json", JSON_REGEX, PINNED, "package.json", SCRIPT),
        (
            "./m/{x,package}.json",
            JSON_REGEX,
            INHERITED,
            "package.json",
            SCRIPT,
        ),
        (
            "m/package.json",
            JSON_REGEX,
            private,
            "package.json",
            SCRIPT,
        ),
        (
            "m/package.json",
            JSON_REGEX,
            INHERITED,
            "package.json",
            &trailing_comma,
        ),
        ("m/deno.json", JSON_REGEX, INHERITED, "deno.json", SCRIPT),
        (
            "m/project.json",
            JSON_REGEX,
            INHERITED,
            "project.json",
            SCRIPT,
        ),
        (
            "m/pyproject.toml",
            toml_regex,
            INHERITED,
            "pyproject.toml",
            python,
        ),
        (
            "m/project.toml",
            toml_regex,
            INHERITED,
            "project.toml",
            project_toml,
        ),
        (
            "m/pubspec.yaml",
            "version: (.*)",
            INHERITED,
            "pubspec.yaml",
            yaml,
        ),
        (
            "m/project.yaml",
            "version: (.*)",
            INHERITED,
            "project.yaml",
            yaml,
        ),
        (
            "m/project.yml",
            "version: (.*)",
            INHERITED,
            "project.yml",
            yaml,
        ),
        (
            "m/gradle.properties",
            "NAME=(.*)",
            INHERITED,
            "gradle.properties",
            gradle,
        ),
    ] {
        let r = bumped(path, regex, member, name, manifest);
        let file = format!("m/{name}");
        let released = content(r.path(), &file);
        assert_ne!(released, *manifest);

        let error = refusal(r.path());

        let expected = format!("version mismatch in {file}: expected 1.1.0, found 1.0.0");
        assert!(error.contains(&expected), "{path} {file}: {error}");

        // The manifest can also have the version of the release in all fields.
        git(r.path(), &["tag", "--delete", "v1.1.0"]);
        write(r.path(), &file, released.replace("1.0.0", "1.1.0"));
        git(r.path(), &["commit", "--all", "--amend", "--no-edit"]);
        assert_accepted(r.path());
    }
}

#[test]
fn an_entry_that_updates_only_another_field_of_a_manifest_is_accepted() {
    let dependency = "{\"version\": \"0.3.0\", \"dependencies\": {\"x\": \"1.0.0\"}}\n";
    let build = "sdk_version: 1.0.0\nversion: '1.1.0+7' # next\n";
    for (regex, name, manifest) in [
        ("\"x\": \"(.*?)\"", "package.json", dependency),
        ("version: (.*)", "pubspec.yaml", build),
        // Not a manifest, so no match is its version.
        (JSON_REGEX, "other.json", SCRIPT),
    ] {
        let r = bumped(&format!("m/{name}"), regex, INHERITED, name, manifest);
        assert_accepted(r.path());
    }
}
