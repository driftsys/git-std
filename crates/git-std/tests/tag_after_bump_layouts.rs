//! `git std tag` accepts the release that `git std bump` made in each layout,
//! and refuses a wrong version in a file that the bump writes.

mod release_support;
mod tag_support;
use release_support::*;
use tag_support::*;

const BOTH_VERSIONS: &str =
    "[package]\nname='root'\nversion='1.0.0'\n[workspace.package]\nversion='1.0.0'\n";

#[test]
fn a_root_manifest_with_two_versions_is_accepted() {
    for member in ["version='1.0.0'", "version.workspace=true", ""] {
        let workspace = match member {
            "" => "",
            _ => "[workspace]\nmembers=['m']\n",
        };
        let manifest = format!("{workspace}{BOTH_VERSIONS}");
        let member_manifest = format!("[package]\nname='m'\n{member}\n");
        let mut files = vec![("Cargo.toml", manifest.as_str()), ("src/lib.rs", "")];
        if !member.is_empty() {
            files.extend([
                ("m/Cargo.toml", member_manifest.as_str()),
                ("m/src/lib.rs", ""),
            ]);
        }
        let r = project("", &files);

        assert_bump_is_accepted(r.path(), &[]);

        let released = std::fs::read_to_string(r.path().join("Cargo.toml")).unwrap();
        let old = released.replacen("1.1.0", "1.0.0", 1);
        assert_ne!(old, released);
        assert_mismatch(r.path(), "Cargo.toml", &old);
        if member == "version='1.0.0'" {
            assert_mismatch(r.path(), "m/Cargo.toml", &member_manifest);
        }
    }
}

#[test]
fn a_source_without_a_match_is_accepted() {
    let entry = "version_files=[{path='apps/*', regex='app (.*)'}]\n";
    let r = project(
        entry,
        &[("apps/one", "app 1.0.0\n"), ("apps/two", "nothing\n")],
    );
    write(r.path(), "apps/image", [0x89, 0x50, 0x00, 0xff]);
    commit_all(r.path(), "chore: add an image");

    assert_bump_is_accepted(r.path(), &[]);

    assert_mismatch(r.path(), "apps/one", "app 1.0.0\n");
}

/// A bump stops at such a file, so it did not make this release.
#[test]
fn a_configured_source_in_utf16_is_still_refused() {
    let entry = "version_files=[{path='app.txt', regex='app (.*)'}]\n";
    let r = project(entry, &[]);
    write(r.path(), "app.txt", [0xff, 0xfe, b'a', 0x00]);
    commit_all(r.path(), "chore(release): 1.0.0");

    let output = tag(r.path(), &["HEAD", "--dry-run"]);

    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(error.contains("unreadable configured version"), "{error}");
}

#[test]
fn a_plain_version_file_with_an_entry_without_a_match_is_accepted() {
    let entry = "version_files=[{path='VERSION', regex='app (.*)'}]\n";
    let r = project(entry, &[]);

    assert_bump_is_accepted(r.path(), &[]);

    assert_mismatch(r.path(), "VERSION", "1.0.0\n");
}

#[test]
fn a_missing_configured_source_is_accepted() {
    let entry = "version_files=[{path='missing.txt', regex='app (.*)'}]\n";
    let r = project(entry, &[]);

    assert_bump_is_accepted(r.path(), &[]);

    assert_mismatch(r.path(), "VERSION", "1.0.0\n");
}

#[test]
fn a_cargo_workspace_without_members_ignores_other_directories() {
    let shared = "[workspace.package]\nversion='1.0.0'\n";
    for members in ["[workspace]\n", "[workspace]\nmembers=[]\n"] {
        let cargo = format!("{members}{shared}");
        for (name, root, member) in [
            ("VERSION", "1.0.0\n", "1.0.0\n"),
            (
                "package.json",
                r#"{"version": "1.0.0", "workspaces": ["packages/web"]}"#,
                r#"{"name": "web", "version": "1.0.0"}"#,
            ),
            (
                "deno.json",
                r#"{"version": "1.0.0", "workspace": ["./packages/web"]}"#,
                r#"{"name": "web", "version": "1.0.0"}"#,
            ),
        ] {
            let other = format!("packages/web/{name}");
            let r = project(
                "",
                &[("Cargo.toml", &cargo), (name, root), (&other, member)],
            );

            assert_bump_is_accepted(r.path(), &[]);

            assert_mismatch(r.path(), name, root);
        }
    }
}

#[test]
fn a_crate_that_is_a_member_by_a_path_dependency_is_not_checked() {
    let root = "[workspace]\n[package]\nname='root'\nversion='1.0.0'\n\
                [dependencies]\nx={path='libs/x'}\n";
    let r = project(
        "",
        &[
            ("Cargo.toml", root),
            ("src/lib.rs", ""),
            (
                "libs/x/Cargo.toml",
                "[package]\nname='x'\nversion='1.0.0'\n",
            ),
            ("libs/x/src/lib.rs", ""),
            ("libs/x/VERSION", "1.0.0\n"),
        ],
    );

    assert_bump_is_accepted(r.path(), &[]);

    assert_mismatch(r.path(), "Cargo.toml", root);
}

const PACKAGE: &str = "monorepo=true\n[[packages]]\nname='a'\npath='one'\n";

#[test]
fn a_stable_bump_of_a_monorepo_is_accepted() {
    let r = project(PACKAGE, &[("one/VERSION", "1.0.0\n")]);

    assert_bump_is_accepted(r.path(), &["--stable"]);

    assert_eq!(
        git(r.path(), &["log", "-1", "--format=%s"]),
        "chore(release): 2.0.0"
    );
    assert_mismatch(r.path(), "VERSION", "1.0.0\n");
}

#[test]
fn a_mismatch_names_the_path_in_the_repository() {
    for (config, name, old, content) in [
        (PACKAGE, "one/VERSION", "1.0.0\n", "0.9.0\n"),
        (
            PACKAGE,
            "one/package.json",
            r#"{"version": "1.0.0"}"#,
            r#"{"version": "0.9.0"}"#,
        ),
        (
            "monorepo=true\n[[packages]]\nname='a'\npath='one'\n\
             version_files=[{path='app.txt', regex='app (.*)'}]\n",
            "one/app.txt",
            "app 1.0.0\n",
            "app 0.9.0\n",
        ),
    ] {
        let r = project(config, &[(name, old)]);
        git(r.path(), &["tag", "a@1.0.0"]);
        write(r.path(), "one/new", "new\n");
        commit_all(r.path(), "feat: add to the package");
        bump(r.path(), &[]);

        let error = refused_with(r.path(), name, content);

        assert!(error.contains(&format!("mismatch in {name}: ")), "{error}");
    }
}

#[test]
fn a_release_with_a_stale_shared_version_is_refused() {
    let r = project("", &[]);
    let manifest =
        "[package]\nname='root'\nversion='1.1.0'\n[workspace.package]\nversion='1.0.0'\n";
    write(r.path(), "Cargo.toml", manifest);
    commit_all(r.path(), "chore(release): 1.1.0");
    write(r.path(), "VERSION", "1.1.0\n");
    git(r.path(), &["commit", "--all", "--amend", "--no-edit"]);

    let output = tag(r.path(), &["HEAD", "--dry-run"]);

    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(error.contains("version mismatch in Cargo.toml"), "{error}");
}
