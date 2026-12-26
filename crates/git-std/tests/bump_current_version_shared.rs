//! Without a release tag, the current version includes the shared version that
//! the bump also writes.

mod release_support;
mod tag_support;
use release_support::*;
use std::path::Path;
use tag_support::*;

fn manifest(own: &str, shared: &str) -> String {
    format!(
        "[package]\nname='r'\nversion='{own}'\npublish=false\n\
         [workspace.package]\nversion='{shared}'\n"
    )
}

/// A project with a new feature and no release tag, unless `tagged`.
fn project_with(manifest: &str, tagged: bool) -> tempfile::TempDir {
    let r = repo("", "1.0.0\n", "chore: initial");
    git(r.path(), &["rm", "-q", "VERSION"]);
    write(r.path(), "Cargo.toml", manifest);
    write(r.path(), "src/lib.rs", "");
    commit_all(r.path(), "chore: add the manifest");
    if tagged {
        git(r.path(), &["tag", "v1.0.0"]);
    }
    write(r.path(), "new", "new\n");
    commit_all(r.path(), "feat: add");
    r
}

fn released(root: &Path) -> String {
    std::fs::read_to_string(root.join("Cargo.toml")).unwrap()
}

#[test]
fn the_higher_of_the_two_versions_is_the_current_one() {
    for (own, shared, next) in [
        ("1.0.0", "5.0.0", "5.1.0"),
        ("5.0.0", "1.0.0", "5.1.0"),
        ("0.0.0", "1.4.0", "1.5.0"),
    ] {
        let r = project_with(&manifest(own, shared), false);

        bump(r.path(), &[]);

        assert_eq!(released(r.path()), manifest(next, next), "{own} {shared}");
    }
}

/// In a monorepo, the bump of the root does not write the shared version.
#[test]
fn the_shared_version_of_a_monorepo_does_not_count() {
    let r = project_with(&manifest("1.0.0", "5.0.0"), false);
    let config = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"a\"\n";
    write(r.path(), ".git-std.toml", config);
    write(r.path(), "a/VERSION", "1.0.0\n");
    commit_all(r.path(), "chore: add the configuration");

    bump(r.path(), &[]);

    assert_eq!(released(r.path()), manifest("1.1.0", "5.0.0"));
}

#[test]
fn a_release_tag_still_gives_the_current_version() {
    let r = project_with(&manifest("1.0.0", "5.0.0"), true);

    bump(r.path(), &[]);

    assert_eq!(released(r.path()), manifest("1.1.0", "1.1.0"));
}

#[test]
fn a_comment_after_a_header_does_not_hide_a_version() {
    let manifest = |own: &str, shared: &str| {
        format!(
            "[package] # own\nname='r'\nversion='{own}'\n\
             [workspace.package]\nversion='{shared}'\n"
        )
    };
    let r = project_with(&manifest("2.0.0", "1.0.0"), false);

    bump(r.path(), &[]);

    assert_eq!(released(r.path()), manifest("2.1.0", "2.1.0"));
}

#[test]
fn a_member_file_moves_only_with_its_crate() {
    let comments = "[workspace]\nmembers=['m']\n[package] # own\nname='r'\nversion='1.0.0'\n\
                    [workspace.package] # shared\nversion='1.0.0'\n";
    // A version that is not a string is not written, and neither is the shared one.
    let not_a_string = comments.replacen("'1.0.0'", "1", 1);
    for (root, version) in [(comments, "1.1.0"), (&not_a_string, "1.0.0")] {
        let r = project_with(root, true);
        write(
            r.path(),
            "m/Cargo.toml",
            "[package]\nname='m'\nversion.workspace=true\n",
        );
        write(r.path(), "m/src/lib.rs", "");
        write(r.path(), "m/VERSION", "1.0.0\n");
        commit_all(r.path(), "feat: add a member");

        bump(r.path(), &[]);

        assert_eq!(released(r.path()), root.replace("1.0.0", version));
        let file = std::fs::read_to_string(r.path().join("m/VERSION")).unwrap();
        assert_eq!(file, format!("{version}\n"));
    }
}

/// The pattern of the entry ends before the pre-release part, which the built-in
/// update already wrote.
#[test]
fn an_entry_for_the_shared_version_does_not_write_the_suffix_again() {
    for (args, expected) in [
        (&["--prerelease", "rc"][..], "1.1.0-rc.0"),
        (&["--release-as", "1.1.0+build.5"][..], "1.1.0+build.5"),
    ] {
        let config = "version_files=[{path='Cargo.toml', \
                      regex='package\\]\\nversion= ?.(\\d+\\.\\d+\\.\\d+)'}]\n";
        let r = project_with("[workspace.package]\nversion='1.0.0'\n", true);
        write(r.path(), ".git-std.toml", config);
        commit_all(r.path(), "chore: add the entry");

        let output = std::process::Command::new(env!("CARGO_BIN_EXE_git-std"))
            .current_dir(r.path())
            .arg("bump")
            .args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap();

        assert!(output.status.success(), "{output:?}");
        assert_eq!(
            released(r.path()),
            format!("[workspace.package]\nversion='{expected}'\n")
        );
        let printed = String::from_utf8(output.stderr).unwrap();
        assert!(!printed.contains("1.1.0 \u{2192} 1.1.0"), "{printed}");
    }
}
