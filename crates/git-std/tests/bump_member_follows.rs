//! A `VERSION` file in a workspace member follows the version of its crate.

mod version_file_support;
use version_file_support::*;

const MEMBERS: &str = "[workspace]\nmembers = [\"m\", \"n\"]\n";

/// The file changes only if it has the version of the crate, and the crate changes.
/// `git std tag` accepts each release.
#[test]
fn the_file_changes_only_together_with_the_crate() {
    let own = "[package]\nname = \"m\"\nversion = \"1.0.0\"\n";
    for (manifest, content, expected) in [
        (own, "1.0.0\n", "1.1.0\n"),
        (own, "0.9.0\n", "0.9.0\n"),
        (own, "9.0.2\n", "9.0.2\n"),
        (INHERITED, "1.0.0\n", "1.1.0\n"),
        (INHERITED, "0.9.0\n", "0.9.0\n"),
        (INHERITED, "9.0.2\n", "9.0.2\n"),
    ] {
        for private in [false, true] {
            let manifest = format!(
                "{manifest}{}",
                if private { "publish = false\n" } else { "" }
            );
            // The bump does not change the own version of a private crate.
            let is_fixed = private && manifest.contains("1.0.0");
            let repo = repository(&[
                ("Cargo.toml", WORKSPACE),
                ("m/Cargo.toml", &manifest),
                ("m/VERSION", content),
                ("n/Cargo.toml", PACKAGE),
            ]);
            succeeds(repo.path(), &["bump", "--no-tag"]);
            let expected = if is_fixed { content } else { expected };
            assert_eq!(released(repo.path(), "m/VERSION"), expected, "{manifest}");
            succeeds(repo.path(), &["tag", "HEAD"]);
        }
    }
}

#[test]
fn an_unrelated_version_does_not_decide_the_first_release() {
    let repo = repository(&[
        ("Cargo.toml", WORKSPACE),
        ("m/Cargo.toml", INHERITED),
        ("m/VERSION", "9.0.2\n"),
        ("n/Cargo.toml", PACKAGE),
    ]);
    git(repo.path(), &["tag", "-d", "v1.0.0"]);
    succeeds(repo.path(), &["bump"]);
    assert_eq!(
        git(repo.path(), &["tag", "--points-at", "HEAD"]),
        "v1.1.0\n"
    );
}

/// Only in monorepo mode does the bump of the root change `[package]`, but not
/// `[workspace.package]`.
#[test]
fn the_file_of_a_member_follows_the_shared_version_only_if_it_changes() {
    let root = format!(
        "[package]\nname = \"r\"\nversion = \"1.0.0\"\n{MEMBERS}\
         [workspace.package]\nversion = \"0.5.0\"\n"
    );
    let monorepo = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"a\"\n";
    for (config, expected) in [("", "1.1.0\n"), (monorepo, "0.5.0\n")] {
        let repo = repository(&[
            (".git-std.toml", config),
            ("Cargo.toml", &root),
            ("a/VERSION", "1.0.0\n"),
            ("m/Cargo.toml", INHERITED),
            ("m/VERSION", "0.5.0\n"),
            ("n/Cargo.toml", PACKAGE),
        ]);
        let output = succeeds(repo.path(), &["bump"]);
        assert_eq!(released(repo.path(), "m/VERSION"), expected, "{config}");
        let is_named = text(&output.stderr).contains("m/VERSION");
        assert_eq!(is_named, config.is_empty(), "{output:?}");
    }
}

/// The entry changes the version of the private crate.
#[test]
fn the_file_follows_a_manifest_with_an_entry() {
    let config = "[[version_files]]\npath = \"m/Cargo.toml\"\nregex = 'version = \"(.+)\"'\n";
    let private = "[package]\nname = \"m\"\nversion = \"1.0.0\"\npublish = false\n";
    let repo = repository(&[
        (".git-std.toml", config),
        ("Cargo.toml", MEMBERS),
        ("m/Cargo.toml", private),
        ("m/VERSION", "1.0.0\n"),
        ("n/Cargo.toml", PACKAGE),
    ]);
    let plan = succeeds(repo.path(), &["bump", "--dry-run", "--format", "json"]);
    succeeds(repo.path(), &["bump", "--no-tag"]);
    assert_eq!(released(repo.path(), "m/VERSION"), "1.1.0\n");
    assert_exact_hash(repo.path(), &plan.stdout, "m/VERSION");
}

/// The entry is for another file, or its pattern does not match.
#[test]
fn an_entry_that_does_not_match_does_not_replace_the_update() {
    for (pattern, file) in [
        ("m/*", "m/VERSION"),
        ("m/VERSION", "m/VERSION"),
        ("V*", "VERSION"),
    ] {
        let config = format!("[[version_files]]\npath = \"{pattern}\"\nregex = 'app=(.+)'\n");
        let repo = repository(&[
            (".git-std.toml", &config),
            ("Cargo.toml", WORKSPACE),
            ("m/Cargo.toml", INHERITED),
            ("n/Cargo.toml", PACKAGE),
            (file, "1.0.0\n"),
        ]);
        let plan = succeeds(repo.path(), &["bump", "--dry-run", "--format", "json"]);
        let output = succeeds(repo.path(), &["bump"]);
        assert_eq!(released(repo.path(), file), "1.1.0\n", "{pattern}");
        assert!(text(&output.stderr).contains("did not match"), "{output:?}");
        assert_exact_hash(repo.path(), &plan.stdout, file);
    }
}

/// The path leaves the directory of the workspace, but not the repository.
#[test]
fn the_file_of_a_member_next_to_the_workspace_changes() {
    let config = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"a\"\n";
    let repo = repository(&[
        (".git-std.toml", config),
        (
            "a/Cargo.toml",
            "[workspace]\nmembers = [\"../m\"]\n[workspace.package]\nversion = \"1.0.0\"\n",
        ),
        (
            "m/Cargo.toml",
            "[package]\nname = \"m\"\nversion = \"1.0.0\"\n",
        ),
        ("m/VERSION", "1.0.0\n"),
    ]);
    succeeds(repo.path(), &["bump"]);
    assert!(released(repo.path(), "m/Cargo.toml").contains("1.1.0"));
    assert_eq!(released(repo.path(), "m/VERSION"), "1.1.0\n");
}

/// The files of a submodule belong to another repository.
#[test]
fn the_file_in_a_submodule_does_not_change() {
    let repo = repository(&[("Cargo.toml", WORKSPACE), ("n/Cargo.toml", PACKAGE)]);
    let path = repo.path();
    let module = path.join("m");
    git(path, &["rm", "--quiet", "-r", "m"]);
    std::fs::create_dir_all(&module).unwrap();
    std::fs::write(module.join("Cargo.toml"), INHERITED).unwrap();
    std::fs::write(module.join("VERSION"), "1.0.0\n").unwrap();
    git(&module, &["init", "--quiet"]);
    git(&module, &["config", "user.name", "Test"]);
    git(&module, &["config", "user.email", "test@test.com"]);
    git(&module, &["add", "."]);
    git(&module, &["commit", "--quiet", "-m", "feat: add"]);
    let entry = "[submodule \"m\"]\n\tpath = m\n\turl = ./m\n";
    std::fs::write(path.join(".gitmodules"), entry).unwrap();
    git(path, &["-c", "advice.addEmbeddedRepo=false", "add", "."]);
    git(path, &["commit", "--quiet", "-m", "feat: add a submodule"]);
    succeeds(path, &["bump"]);
    assert_eq!(git(path, &["status", "--porcelain"]), "");
    let content = std::fs::read_to_string(module.join("VERSION")).unwrap();
    assert_eq!(content, "1.0.0\n");
}

/// The release contains the new version in the target.
#[cfg(unix)]
#[test]
fn a_link_to_a_file_that_the_bump_updates_stays() {
    let entry = "[[version_files]]\npath = \"VERSION\"\nregex = 'v(.+)'\n";
    let plain = "[[version_files]]\npath = \"VERSION\"\nregex = '(.+)'\n";
    let member = [
        ("Cargo.toml", WORKSPACE),
        ("m/Cargo.toml", INHERITED),
        ("n/Cargo.toml", PACKAGE),
    ];
    for (config, before, after) in [
        ("", "1.0.0\n", "1.1.0\n"),
        (entry, "v1.0.0\n", "v1.1.0\n"),
        (plain, "1.0.0\n", "1.1.0\n"),
    ] {
        let files = [
            &[(".git-std.toml", config), ("VERSION", before)][..],
            &member,
        ]
        .concat();
        let repo = repository(&files);
        let path = repo.path();
        std::os::unix::fs::symlink("../VERSION", path.join("m/VERSION")).unwrap();
        git(path, &["add", "."]);
        git(path, &["commit", "--quiet", "-m", "feat: link"]);
        let output = succeeds(path, &["bump"]);
        assert_eq!(released(path, "VERSION"), after);
        assert!(!text(&output.stderr).contains("m/VERSION"), "{output:?}");
        let entry = git(path, &["ls-tree", "HEAD", "m/VERSION"]);
        assert!(entry.starts_with("120000"), "{entry}");
    }
}

/// Each package has its own version, so the target has the wrong one.
#[cfg(unix)]
#[test]
fn a_link_of_a_package_to_the_file_of_the_root_stops_the_bump() {
    let config = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"a\"\n";
    let repo = repository(&[(".git-std.toml", config), ("VERSION", "1.0.0\n")]);
    let path = repo.path();
    std::os::unix::fs::symlink("../VERSION", path.join("a/VERSION")).unwrap();
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", "feat: link"]);
    let output = std_command(path, &["bump"]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let message = "cannot update a/VERSION: symbolic link";
    assert!(text(&output.stderr).contains(message), "{output:?}");
}

/// Git cannot add the file to the release, or restore it.
#[test]
fn the_file_of_a_member_outside_the_repository_does_not_change() {
    let outside = tempfile::tempdir().unwrap();
    let repo = repository(&[("n/Cargo.toml", PACKAGE)]);
    let path = repo.path();
    let name = outside.path().file_name().unwrap().to_str().unwrap();
    std::fs::write(outside.path().join("Cargo.toml"), INHERITED).unwrap();
    std::fs::write(outside.path().join("VERSION"), "1.0.0\n").unwrap();
    let root = format!(
        "[workspace]\nmembers = [\"../{name}\", \"n\"]\n\
         [workspace.package]\nversion = \"1.0.0\"\n"
    );
    std::fs::write(path.join("Cargo.toml"), root).unwrap();
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", "feat: add a workspace"]);
    succeeds(path, &["bump"]);
    assert_eq!(git(path, &["status", "--porcelain"]), "");
    let content = std::fs::read_to_string(outside.path().join("VERSION")).unwrap();
    assert_eq!(content, "1.0.0\n");
}
