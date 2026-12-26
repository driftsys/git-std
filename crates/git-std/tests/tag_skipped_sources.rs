//! Configured files that `git std tag` skips or refuses.

mod release_support;
mod tag_support;
use release_support::*;
use tag_support::*;

const SUBJECT: &str = "chore(release): 1.1.0";

fn entries(paths: &[&str]) -> String {
    let entry = |path: &&str| format!("{{path='{path}', regex='app (.*)'}}");
    let entries: Vec<_> = paths.iter().map(entry).collect();
    format!("version_files=[{}]\n", entries.join(", "))
}

#[test]
fn a_skipped_entry_does_not_end_the_check_of_later_entries() {
    for paths in [&["a.txt", "b.txt"][..], &["gone.txt", "b.txt"], &["*.txt"]] {
        let config = entries(paths);
        let files = [("a.txt", "nothing\n"), ("b.txt", "app 1.0.0\n")];
        let r = release(&config, &files, SUBJECT);

        let error = refusal(r.path());

        assert!(error.contains("mismatch in b.txt"), "{error}");
    }
}

#[test]
fn a_configured_file_that_cannot_be_read_is_refused() {
    for content in [&b"app 1.0.0 \xe9\n"[..], &[0xfe, 0xff, 0x00, b'a']] {
        let r = release(&entries(&["app.txt"]), &[], "chore: initial");
        write(r.path(), "app.txt", content);
        commit_all(r.path(), SUBJECT);

        let error = refusal(r.path());

        assert!(
            error.contains("unreadable configured version: app.txt"),
            "{error}"
        );
    }
}

/// A bump writes into a submodule and then cannot stage the file.
#[test]
fn a_literal_path_in_a_submodule_or_behind_a_link_to_one_is_refused() {
    let r = release(&entries(&["sub/app.txt"]), &[], "chore: initial");
    commit_entry(r.path(), "160000", b"", "sub", SUBJECT);
    assert!(refusal(r.path()).contains("missing version source: sub/app.txt"));

    let files = [("stored/app.txt", "app 1.0.0\n")];
    let r = release(&entries(&["x/linked/app.txt"]), &files, "chore: initial");
    commit_entry(r.path(), "120000", b"../stored", "x/linked", SUBJECT);
    assert!(refusal(r.path()).contains("not a regular file: x/linked/app.txt"));
}

/// A bump stops at such a path, because it cannot read a directory.
#[cfg(unix)]
#[test]
fn a_literal_path_that_names_a_directory_link_or_a_submodule_is_refused() {
    let files = [("stored/x", "")];
    for (mode, content) in [("120000", &b"stored"[..]), ("160000", b"")] {
        let r = release(&entries(&["app.txt"]), &files, "chore: initial");
        commit_entry(r.path(), mode, content, "app.txt", SUBJECT);

        let error = refusal(r.path());

        assert!(error.contains("missing version source: app.txt"), "{error}");
    }
}

/// On a file system that ignores case, the bump changes the file and does not
/// commit it.
#[test]
fn a_path_that_differs_only_in_case_is_refused() {
    let files = [("docs/Version.txt", "app 1.0.0\n")];
    let r = release(&entries(&["docs/version.txt"]), &files, SUBJECT);

    let error = refusal(r.path());

    assert!(error.contains("docs/version.txt"), "{error}");
    assert!(error.contains("docs/Version.txt"), "{error}");
}

#[test]
fn a_file_of_a_package_with_brackets_in_its_path_is_checked() {
    let config = "monorepo=true\n[[packages]]\nname='a'\npath='apps/[a]'\n\
                  version_files=[{path='app.txt', regex='app (.*)'}]\n";
    let files = [("apps/[a]/app.txt", "app 1.0.0\n")];
    let r = release(config, &files, "chore(release): a@1.1.0");

    let error = refusal(r.path());

    assert!(error.contains("mismatch in apps/[a]/app.txt"), "{error}");
}

#[test]
fn a_star_of_a_pattern_stays_in_its_directory() {
    let config = "version_files=[{path='apps/*', regex='app (.*)'}]\n";
    let r = project(config, &[("apps/a", "app 1.0.0\n")]);
    let pointer = "version https://git-lfs.github.com/spec/v1\noid sha256:0\nsize 1\n";
    write(r.path(), "apps/web/public/logo.png", pointer);
    commit_all(r.path(), "chore: add an image");

    assert_bump_is_accepted(r.path(), &[]);
}

#[test]
fn a_glob_without_a_file_is_still_refused() {
    let r = release(&entries(&["gone/*"]), &[], SUBJECT);

    assert!(refusal(r.path()).contains("missing version source: gone/*"));
}

#[test]
fn an_entry_without_a_match_is_no_version_source() {
    let config = entries(&["app.txt"]);
    let r = release(&config, &[("app.txt", "nothing\n")], "chore: initial");
    git(r.path(), &["rm", "-q", "VERSION"]);
    git(r.path(), &["commit", "-m", SUBJECT]);

    let value = ok(tag(r.path(), &["HEAD", "--dry-run", "--format", "json"]));

    assert_eq!(value["tags"][0]["version_basis"], "release_subject");
}

#[test]
fn a_mismatch_in_a_package_manifest_names_its_path() {
    let config = "monorepo=true\n[[packages]]\nname='a'\npath='one'\n";
    for (name, content) in [
        ("one/Cargo.toml", "[package]\nname='a'\nversion='1.0.0'\n"),
        ("one/pubspec.yaml", "version: 1.0.0\n"),
    ] {
        let r = release(config, &[(name, content)], "chore(release): a@1.1.0");

        let error = refusal(r.path());

        assert!(error.contains(&format!("mismatch in {name}: ")), "{error}");
    }
}
