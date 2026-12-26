//! `git std tag` on a monorepo release in which a package does not have its own
//! version in a manifest.

mod tag_support;
use std::path::Path;
use tag_support::*;

const PACKAGE: &str = "monorepo=true\n[[packages]]\nname='a'\npath='one'\n";
const INHERITS: &str = "[package]\nname='a'\nversion.workspace=true\nedition='2021'\n";
const WORKSPACE: &str = "[workspace]\nmembers=['one']\nresolver='2'\n";

/// The files of a workspace in which the package `a` inherits its version.
/// `manifest` is the end of the root manifest.
fn inherited(manifest: &str) -> Vec<(&'static str, String)> {
    vec![
        (".git-std.toml", PACKAGE.into()),
        ("Cargo.toml", format!("{WORKSPACE}{manifest}")),
        ("src/lib.rs", String::new()),
        ("one/Cargo.toml", INHERITS.into()),
        ("one/src/lib.rs", String::new()),
    ]
}

/// The files of a repository in which the package `a` has the path `path`, which
/// names the root, and also a version of its own in `a.txt`.
fn in_the_root(path: &str) -> Vec<(&'static str, String)> {
    let config = PACKAGE.replace("'one'", &format!("'{path}'"));
    let version_file = "version_files=[{path='a.txt', regex='a (.*)'}]\n";
    vec![
        (".git-std.toml", config + version_file),
        ("VERSION", "2.0.0\n".into()),
        ("a.txt", "a 1.0.0\n".into()),
    ]
}

const SHARED: &str = "[workspace.package]\nversion='2.0.0'\n";
const ROOT_CRATE: &str =
    "[workspace.package]\nversion='1.0.0'\n[package]\nname='r'\nversion='2.0.0'\nedition='2021'\n";

fn commit(root: &Path, files: &[(&str, String)], message: &str) {
    for (name, content) in files {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
    git(root, &["add", "."]);
    git(root, &["commit", "-m", message]);
}

/// Bump `files` with the root at 2.0.0 and the package `a` at 1.0.0. The root
/// has no change for a new version if `new_root` is false.
fn release(files: &[(&str, String)], new_root: bool) -> tempfile::TempDir {
    let r = repo("", "2.0.0", "chore: initial");
    let root = r.path();
    std::fs::remove_file(root.join("VERSION")).unwrap();
    commit(root, files, "chore: add files");
    git(root, &["tag", "v2.0.0"]);
    git(root, &["tag", "a@1.0.0"]);
    commit(root, &[("one/new", String::new())], "feat: add");
    if !new_root {
        git(root, &["tag", "--force", "v2.0.0"]);
    }
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_git-std"))
        .current_dir(root)
        .args(["bump", "--no-tag"])
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("CARGO_NET_OFFLINE", "true")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    r
}

/// Tag the release and return the new tags.
fn tagged(root: &Path) -> String {
    ok(tag(root, &["HEAD"]));
    git(root, &["tag", "--points-at", "HEAD"])
}

fn assert_refused(root: &Path, message: &str) {
    let output = tag(root, &["HEAD"]);
    assert_eq!(output.status.code(), Some(1), "{message}: {output:?}");
    let text = String::from_utf8(output.stderr).unwrap();
    assert!(text.contains(message), "{message}: {text}");
    assert_eq!(git(root, &["tag", "--points-at", "HEAD"]).trim(), "");
}

fn amend(root: &Path, file: &str, old: &str, new: &str) {
    let content = std::fs::read_to_string(root.join(file)).unwrap();
    assert!(content.contains(old), "{content}");
    std::fs::write(root.join(file), content.replace(old, new)).unwrap();
    git(root, &["commit", "--all", "--amend", "--no-edit"]);
}

#[test]
fn a_package_that_inherits_its_version_is_accepted() {
    for manifest in [SHARED, ROOT_CRATE] {
        let r = release(&inherited(manifest), true);
        assert_eq!(tagged(r.path()).trim(), "a@1.1.0\nv2.1.0", "{manifest}");

        let r = release(&inherited(manifest), false);
        assert_eq!(tagged(r.path()).trim(), "a@1.1.0", "{manifest}");
    }
}

#[test]
fn the_shared_version_must_be_the_one_of_the_root() {
    let r = release(&inherited(SHARED), true);
    amend(r.path(), "Cargo.toml", "2.1.0", "1.1.0");
    assert_refused(r.path(), "expected 2.1.0, found 1.1.0");
}

#[test]
fn a_shared_version_next_to_a_root_crate_must_be_a_string() {
    let r = release(&inherited(ROOT_CRATE), true);
    amend(r.path(), "Cargo.toml", "version='1.0.0'", "version=1");
    assert_refused(r.path(), "version in Cargo.toml must be a string");
}

#[test]
fn the_version_of_a_root_crate_is_still_checked() {
    let r = release(&inherited(ROOT_CRATE), true);
    amend(r.path(), "Cargo.toml", "2.1.0", "2.0.0");
    assert_refused(r.path(), "expected 2.1.0, found 2.0.0");
}

/// Its other files have the version of its tag.
#[test]
fn the_other_files_of_a_package_that_inherits_its_version_are_checked() {
    let mut files = inherited(SHARED);
    files.push(("one/package.json", "{\"version\": \"1.0.0\"}".into()));
    let r = release(&files, true);
    amend(r.path(), "one/package.json", "1.1.0", "2.1.0");
    assert_refused(r.path(), "expected 1.1.0, found 2.1.0");
}

#[test]
fn a_package_in_the_root_is_accepted() {
    for path in [".", "./"] {
        let r = release(&in_the_root(path), true);
        assert_eq!(tagged(r.path()).trim(), "a@1.1.0\nv2.1.0", "{path}");

        let r = release(&in_the_root(path), false);
        assert_eq!(tagged(r.path()).trim(), "a@1.1.0", "{path}");
    }
}

#[test]
fn the_files_of_a_package_in_the_root_are_checked() {
    // The root and the package share this file. It has the version of the root.
    let r = release(&in_the_root("."), true);
    amend(r.path(), "VERSION", "2.1.0", "1.1.0");
    assert_refused(r.path(), "expected 2.1.0, found 1.1.0");

    // Without a new version of the root, it has the one of the package.
    let r = release(&in_the_root("."), false);
    amend(r.path(), "VERSION", "1.1.0", "2.0.0");
    assert_refused(r.path(), "expected 1.1.0, found 2.0.0");

    for new_root in [true, false] {
        let r = release(&in_the_root("."), new_root);
        amend(r.path(), "a.txt", "1.1.0", "2.1.0");
        assert_refused(r.path(), "expected 1.1.0, found 2.1.0");
    }
}

/// Cargo lets a workspace list its root as a member.
#[test]
fn a_root_crate_that_is_listed_as_a_member_is_accepted() {
    let mut files = inherited(ROOT_CRATE);
    files[0].1 += "[[packages]]\nname='r'\npath='.'\n";
    files[1].1 = files[1].1.replace("['one']", "['.', 'one']");
    let r = release(&files, true);
    let tags = tagged(r.path());
    for name in ["a@1.1.0", "v2.1.0"] {
        assert!(tags.lines().any(|tag| tag == name), "{tags}");
    }
}

/// A manifest of the package in the root has the version of the root, or the one of
/// the package if the root gets no new version.
#[test]
fn a_manifest_of_the_root_and_a_package_has_the_version_of_the_root() {
    let cargo = "[package]\nname = \"a\"\nversion = \"2.0.0\"\nedition = \"2021\"\n";
    let npm = "{\n  \"name\": \"a\",\n  \"version\": \"2.0.0\"\n}\n";
    for (file, manifest) in [("Cargo.toml", cargo), ("package.json", npm)] {
        let files = [
            (".git-std.toml", PACKAGE.replace("'one'", "'.'")),
            (file, manifest.to_string()),
            ("src/lib.rs", String::new()),
        ];
        for (new_root, version, tags) in [
            (true, "2.1.0", "a@1.1.0\nv2.1.0"),
            (false, "1.1.0", "a@1.1.0"),
        ] {
            let r = release(&files, new_root);
            let written = std::fs::read_to_string(r.path().join(file)).unwrap();
            assert_eq!(written, manifest.replace("2.0.0", version), "{file}");
            assert_eq!(tagged(r.path()).trim(), tags, "{file}");
        }
    }
}

/// The bump writes the version of the root last into a file of both. If only the
/// package lists `VERSION`, it has the version of the package.
#[test]
fn a_version_file_of_the_root_and_a_package_in_the_root_is_accepted() {
    let root = "version_files=[{path='a.txt', regex='a (.*)'}]\n";
    let mut in_both = in_the_root(".");
    in_both[0].1 = in_both[0].1.replacen("true\n", &format!("true\n{root}"), 1);
    let mut built_in = in_the_root(".");
    built_in[0].1 = built_in[0].1.replace(
        "path='a.txt', regex='a (.*)'",
        "path='VERSION', regex='(.+)'",
    );
    for (files, file, version) in [(in_both, "a.txt", "2.1.0"), (built_in, "VERSION", "1.1.0")] {
        let r = release(&files, true);
        assert_eq!(tagged(r.path()).trim(), "a@1.1.0\nv2.1.0", "{file}");

        let r = release(&files, true);
        amend(r.path(), file, version, "3.0.0");
        assert_refused(r.path(), "found 3.0.0");
    }
}

/// The second pattern of the root finds the file, in a subdirectory.
#[test]
fn a_shared_version_file_can_be_in_a_subdirectory() {
    let patterns = "{path='VERSION', regex='(.+)'}, {path='docs/*.txt', regex='a (.*)'}";
    let mut files = in_the_root(".");
    let package = files[0].1.replace("path='a.txt'", "path='docs/a.txt'");
    files[0].1 = package.replacen("true\n", &format!("true\nversion_files=[{patterns}]\n"), 1);
    files[2] = ("docs/a.txt", "a 1.0.0\n".into());
    let r = release(&files, true);
    let written = std::fs::read_to_string(r.path().join("docs/a.txt")).unwrap();
    assert_eq!(written, "a 2.1.0\n");
    assert_eq!(tagged(r.path()).trim(), "a@1.1.0\nv2.1.0");
}

/// The root and the package have separate versions in one file.
#[test]
fn a_version_that_the_root_does_not_write_is_checked() {
    let regex = "regex='a (.*)'";
    let root = "version_files=[{path='a.txt', regex='r (.*)'}]\n";
    let mut custom = in_the_root(".");
    custom[0].1 = custom[0].1.replacen("true\n", &format!("true\n{root}"), 1);
    custom[2].1 = "r 2.0.0\na 1.0.0\n".into();
    // The second pattern finds the first version of this major version.
    let mut major = custom.clone();
    let second = "regex='r (.*)'}, {path='a.txt', regex='(2[.][0-9]+[.][0-9]+)'";
    major[0].1 = major[0].1.replace("regex='r (.*)'", second);
    let mut built_in = in_the_root(".");
    built_in[0].1 = built_in[0]
        .1
        .replace("a.txt", "package.json")
        .replace(regex, "regex='\"a\": *\"([^\"]*)\"'");
    built_in[1] = (
        "package.json",
        "{\"version\": \"2.0.0\", \"a\": \"1.0.0\"}".into(),
    );
    for (files, file) in [
        (custom, "a.txt"),
        (major, "a.txt"),
        (built_in, "package.json"),
    ] {
        let r = release(&files, true);
        assert_eq!(tagged(r.path()).trim(), "a@1.1.0\nv2.1.0", "{file}");

        for wrong in ["2.1.0", "3.0.0"] {
            let r = release(&files, true);
            amend(r.path(), file, "1.1.0", wrong);
            assert_refused(r.path(), &format!("expected 1.1.0, found {wrong}"));
        }
    }
}

/// The root and the package share the manifests.
#[test]
fn the_manifests_of_a_package_in_the_root_are_checked() {
    let mut files = in_the_root(".");
    // The bump does not update this file next to a manifest.
    files.retain(|(name, _)| *name != "VERSION");
    let cargo = "[package]\nname='r'\nversion='2.0.0'\nedition='2021'\n";
    files.push(("Cargo.toml", cargo.into()));
    files.push(("src/lib.rs", String::new()));
    files.push(("package.json", "{\"version\": \"2.0.0\"}".into()));
    for (new_root, version, tags) in [
        (true, "2.1.0", "a@1.1.0\nv2.1.0"),
        (false, "1.1.0", "a@1.1.0"),
    ] {
        let r = release(&files, new_root);
        assert_eq!(tagged(r.path()).trim(), tags);

        for file in ["Cargo.toml", "package.json"] {
            let r = release(&files, new_root);
            amend(r.path(), file, version, "3.0.0");
            assert_refused(r.path(), &format!("expected {version}, found 3.0.0"));
        }
    }
}

/// No package inherits the version here.
#[test]
fn the_shared_version_is_checked_without_a_package_that_inherits_it() {
    let mut files = inherited(SHARED);
    files[3].1 = INHERITS.replace("version.workspace=true", "version='1.0.0'");
    let r = release(&files, true);
    amend(r.path(), "Cargo.toml", "2.1.0", "9.9.9");
    assert_refused(r.path(), "expected 2.1.0, found 9.9.9");
}

#[test]
fn the_result_reports_whether_a_file_is_checked() {
    let mut without_file = in_the_root(".");
    without_file[0].1 = PACKAGE.replace("'one'", "'.'");
    for (files, new_root, expected) in [
        (inherited(SHARED), true, "release_subject"),
        (inherited(SHARED), false, "release_subject"),
        (without_file, true, "release_subject"),
        (in_the_root("."), true, "manifest"),
        (in_the_root("."), false, "manifest"),
    ] {
        let r = release(&files, new_root);
        let output = tag(r.path(), &["HEAD", "--dry-run", "--format", "json"]);
        assert!(output.status.success(), "{output:?}");
        let plan: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let tags = plan["tags"].as_array().unwrap();
        let package = tags.iter().find(|tag| tag["name"] == "a@1.1.0").unwrap();
        assert_eq!(package["version_basis"], expected, "{files:?} {new_root}");
    }
}

/// Without monorepo mode, there is only one version.
#[test]
fn the_shared_version_is_still_checked_without_monorepo_mode() {
    let own = INHERITS.replace("version.workspace=true", "version='2.0.0'");
    for member in [INHERITS, &own] {
        let r = repo("", "2.0.0", "chore: initial");
        let files = [
            ("Cargo.toml", format!("{WORKSPACE}{ROOT_CRATE}")),
            ("one/Cargo.toml", member.to_string()),
        ];
        commit(r.path(), &files, "chore(release): 2.0.0");
        let message = "version mismatch in Cargo.toml: expected 2.0.0, found 1.0.0";
        assert_refused(r.path(), message);
    }
}

/// Without monorepo mode, the packages are not used.
#[test]
fn a_package_in_the_root_is_accepted_without_monorepo_mode() {
    let config = "[[packages]]\nname='a'\npath='.'\n";
    let r = repo(config, "2.0.0", "chore(release): 2.0.0");
    assert_eq!(tagged(r.path()).trim(), "v2.0.0");
}
