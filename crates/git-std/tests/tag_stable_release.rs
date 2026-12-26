//! `git std tag` on a monorepo release of `bump --stable`, which writes one
//! version into all files.

mod release_support;
mod tag_support;
use release_support::*;
use tag_support::*;

const MONOREPO: &str = "monorepo=true\n";
const SUBJECT: &str = "chore(release): 2.0.0";

fn workspace() -> tempfile::TempDir {
    let r = repo(MONOREPO, "1.0.0\n", "chore: initial");
    for (name, content) in [
        (
            "Cargo.toml",
            "[workspace]\nmembers=['crates/*']\n[workspace.package]\nversion='1.0.0'\n",
        ),
        (
            "crates/a/Cargo.toml",
            "[package]\nname='a'\nversion='1.0.0'\n",
        ),
        ("crates/a/src/lib.rs", ""),
        ("crates/a/package.json", r#"{"version": "0.3.0"}"#),
        (
            "crates/b/Cargo.toml",
            "[package]\nname='b'\nversion='0.3.0'\npublish=false\n",
        ),
        ("crates/b/src/lib.rs", ""),
    ] {
        write(r.path(), name, content);
    }
    commit_all(r.path(), "chore: add crates");
    git(r.path(), &["tag", "v1.0.0"]);
    write(r.path(), "new", "new\n");
    commit_all(r.path(), "feat: add");
    r
}

/// A crate with a `package.json` that the bump does not write does not matter.
#[test]
fn a_stable_release_is_accepted_and_a_stale_member_is_refused() {
    let r = workspace();
    assert_bump_is_accepted(r.path(), &["--stable"]);

    assert_mismatch(
        r.path(),
        "crates/a/Cargo.toml",
        "[package]\nname='a'\nversion='1.0.0'\n",
    );
    assert_mismatch(
        r.path(),
        "Cargo.toml",
        "[workspace]\nmembers=['crates/*']\n[workspace.package]\nversion='1.0.0'\n",
    );
}

#[test]
fn a_stale_shared_version_of_a_stable_release_is_refused() {
    for member in ["version='2.0.0'", "version.workspace=true"] {
        let files = [
            (
                "Cargo.toml",
                "[workspace]\nmembers=['m']\n[package]\nname='r'\nversion='2.0.0'\n\
                 [workspace.package]\nversion='1.0.0'\n",
            ),
            ("m/Cargo.toml", &format!("[package]\nname='m'\n{member}\n")),
            ("VERSION", "2.0.0\n"),
        ];
        let r = release(MONOREPO, &files, SUBJECT);

        let error = refusal(r.path());

        assert!(error.contains("mismatch in Cargo.toml"), "{error}");
    }
}
