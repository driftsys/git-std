//! Which part of a bump updates a `VERSION` file, in a workspace member and with an
//! entry in `[[version_files]]`.

mod version_file_support;
use version_file_support::*;

#[test]
fn the_file_of_a_workspace_member_gets_the_version() {
    let private = format!("{INHERITED}publish = false\n");
    for member in [INHERITED, PACKAGE, &private] {
        let repo = repository(&[
            ("Cargo.toml", WORKSPACE),
            ("m/Cargo.toml", member),
            ("m/VERSION", "1.0.0\n"),
            ("n/Cargo.toml", PACKAGE),
        ]);
        let plan = succeeds(repo.path(), &["bump", "--dry-run", "--format", "json"]);
        assert!(text(&plan.stdout).contains("m/VERSION"), "{plan:?}");
        succeeds(repo.path(), &["bump", "--no-tag"]);
        assert_eq!(released(repo.path(), "m/VERSION"), "1.1.0\n", "{member}");
        assert_exact_hash(repo.path(), &plan.stdout, "m/VERSION");
        succeeds(repo.path(), &["tag", "HEAD"]);
    }
}

/// Such a crate has its own version. Git does not release an ignored file.
#[test]
fn an_independent_member_and_an_ignored_file_do_not_change() {
    let private = "[package]\nname = \"m\"\nversion = \"0.3.0\"\npublish = false\n";
    let repo = repository(&[
        (".gitignore", "/n/VERSION\n"),
        ("Cargo.toml", WORKSPACE),
        ("m/Cargo.toml", private),
        ("m/VERSION", "0.3.0\n"),
        ("n/Cargo.toml", PACKAGE),
        ("n/VERSION", "1.0.0\n"),
    ]);
    succeeds(repo.path(), &["bump", "--no-tag"]);
    assert_eq!(released(repo.path(), "m/VERSION"), "0.3.0\n");
    let ignored = std::fs::read_to_string(repo.path().join("n/VERSION")).unwrap();
    assert_eq!(ignored, "1.0.0\n");
    succeeds(repo.path(), &["tag", "HEAD"]);
}

/// In a monorepo, a member that is no package has the version of the root.
#[test]
fn a_member_that_is_a_package_keeps_its_own_version() {
    let config = "monorepo = true\n[[packages]]\nname = \"m\"\npath = \"m\"\n";
    let repo = repository(&[
        (".git-std.toml", config),
        ("Cargo.toml", WORKSPACE),
        (
            "m/Cargo.toml",
            "[package]\nname = \"m\"\nversion = \"1.0.0\"\n",
        ),
        ("m/VERSION", "1.0.0\n"),
        ("n/Cargo.toml", PACKAGE),
        ("n/VERSION", "1.0.0\n"),
    ]);
    git(repo.path(), &["tag", "-d", "v1.0.0"]);
    git(repo.path(), &["tag", "v3.0.0", "HEAD~1"]);
    succeeds(repo.path(), &["bump"]);
    assert_eq!(released(repo.path(), "m/VERSION"), "1.1.0\n");
    assert_eq!(released(repo.path(), "n/VERSION"), "3.1.0\n");
}

/// Only the entry updates the file, so the prefix stays.
#[test]
fn an_entry_of_the_root_or_a_package_replaces_the_update() {
    let entry =
        |table: &str, path: &str| format!("[[{table}]]\npath = \"{path}\"\nregex = 'v(.+)'\n");
    let package =
        |path: &str| format!("monorepo = true\n[[packages]]\nname = \"a\"\npath = \"{path}\"\n");
    let member = [
        ("Cargo.toml", WORKSPACE),
        ("m/Cargo.toml", INHERITED),
        ("n/Cargo.toml", PACKAGE),
    ];
    for (config, file, extra) in [
        (entry("version_files", "VERSION"), "VERSION", &[][..]),
        (entry("version_files", "./m/VERSION"), "m/VERSION", &member),
        (
            entry("version_files", "a/VERSION") + &package("a"),
            "a/VERSION",
            &[],
        ),
        (
            package("a") + &entry("packages.version_files", "VERSION"),
            "a/VERSION",
            &[],
        ),
        (
            package("a") + &entry("packages.version_files", "../VERSION"),
            "VERSION",
            &[],
        ),
        (
            package(".") + &entry("packages.version_files", "VERSION"),
            "VERSION",
            &[],
        ),
    ] {
        // The top-level keys come before the tables.
        let config = match config.split_once("monorepo = true\n") {
            Some((before, after)) => format!("monorepo = true\n{before}{after}"),
            None => config,
        };
        let config = config.as_str();
        let files = [&[(".git-std.toml", config), (file, "v1.0.0\n")], extra].concat();
        let repo = repository(&files);
        let plan = succeeds(repo.path(), &["bump", "--dry-run", "--format", "json"]);
        let output = succeeds(repo.path(), &["bump", "--no-tag"]);
        assert_eq!(released(repo.path(), file), "v1.1.0\n", "{config}");
        // `git std tag` refuses a path outside the package.
        if !config.contains("../") {
            succeeds(repo.path(), &["tag", "HEAD"]);
        }
        assert!(
            !text(&output.stderr).contains("did not match"),
            "{output:?}"
        );
        if !config.contains("monorepo") {
            assert_exact_hash(repo.path(), &plan.stdout, file);
        }
    }
}

/// The bump would change the target, but the release would not contain the change.
#[cfg(unix)]
#[test]
fn a_symbolic_link_stops_the_bump() {
    let custom = "[[version_files]]\npath = \"app.txt\"\nregex = '(.+)'\n";
    let member = [
        ("Cargo.toml", WORKSPACE),
        ("m/Cargo.toml", INHERITED),
        ("n/Cargo.toml", PACKAGE),
    ];
    let packages = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"a\"\n";
    let entry = format!("{packages}[[packages.version_files]]\npath = \"x\"\nregex = '(.+)'\n");
    let version = "1.0.0\n";
    for (link, target, files) in [
        ("VERSION", version, &[][..]),
        ("app.txt", version, &[(".git-std.toml", custom)]),
        ("m/VERSION", version, &member),
        ("Cargo.toml", PACKAGE, &[]),
        ("m/Cargo.toml", PACKAGE, &[member[0], member[2]]),
        ("VERSION", version, &[(".git-std.toml", packages)]),
        ("a/VERSION", version, &[(".git-std.toml", packages)]),
        ("a/x", version, &[(".git-std.toml", &entry)]),
    ] {
        let repo = repository(files);
        let path = repo.path();
        std::fs::write(path.join("target"), target).unwrap();
        std::os::unix::fs::symlink(path.join("target"), path.join(link)).unwrap();
        git(path, &["add", "."]);
        git(path, &["commit", "--quiet", "-m", "feat: link"]);
        let head = git(path, &["rev-parse", "HEAD"]);
        for args in [&["bump"][..], &["bump", "--dry-run"]] {
            let output = std_command(path, args);
            assert_eq!(output.status.code(), Some(2), "{link}: {output:?}");
            let expected = format!("error: cannot update {link}: symbolic link");
            assert!(text(&output.stderr).contains(&expected), "{output:?}");
        }
        let output = std_command(path, &["bump", "--format", "json"]);
        let document: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let code = &document["diagnostics"][0]["code"];
        assert_eq!(code, "GITSTD-IO-WRITE", "{document}");
        assert_eq!(git(path, &["rev-parse", "HEAD"]), head);
        assert_eq!(git(path, &["status", "--porcelain"]), "");
    }
}

/// `--stable` gives the original branch a new root version, also in a monorepo. A bump
/// in which only a package gets a new version does not write the file of the root.
#[cfg(unix)]
#[test]
fn a_symbolic_link_in_the_root_and_the_kind_of_bump() {
    let monorepo = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"a\"\n";
    for config in ["", monorepo] {
        let repo = repository(&[(".git-std.toml", config)]);
        let path = repo.path();
        std::fs::write(path.join("target"), "1.0.0\n").unwrap();
        std::os::unix::fs::symlink("target", path.join("VERSION")).unwrap();
        git(path, &["add", "."]);
        git(path, &["commit", "--quiet", "-m", "feat: link"]);
        let output = std_command(path, &["bump", "--stable", "--yes"]);
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        let message = "error: cannot update VERSION: symbolic link";
        assert!(text(&output.stderr).contains(message), "{output:?}");
        assert_eq!(git(path, &["branch", "--list", "stable*"]), "");
        if !config.is_empty() {
            // Without a commit since its release, the root gets no new version.
            git(path, &["tag", "v1.1.0"]);
            succeeds(path, &["bump", "--package", "a"]);
            assert_eq!(git(path, &["tag", "--points-at", "HEAD"]), "a@1.1.0\n");
        }
        assert_eq!(git(path, &["status", "--porcelain"]), "");
    }
}

#[test]
fn the_plan_has_the_result_of_all_entries_of_a_file() {
    let entry = |name| format!("[[version_files]]\npath = \"VERSION\"\nregex = '{name}(\\S+)'\n");
    let config = entry("x") + &entry("y");
    let repo = repository(&[(".git-std.toml", &config), ("VERSION", "x1.0.0 y1.0.0\n")]);
    let plan = succeeds(repo.path(), &["bump", "--dry-run", "--format", "json"]);
    succeeds(repo.path(), &["bump"]);
    assert_eq!(released(repo.path(), "VERSION"), "x1.1.0 y1.1.0\n");
    assert_exact_hash(repo.path(), &plan.stdout, "VERSION");
}

/// All files get the same version, but an entry of a package replaces the update.
#[test]
fn an_entry_of_a_package_replaces_the_update_of_a_stable_bump() {
    let config = "monorepo = true\n[[packages]]\nname = \"m\"\npath = \"m\"\n\
        [[packages.version_files]]\npath = \"../VERSION\"\nregex = 'v(.+)'\n";
    let repo = repository(&[
        (".git-std.toml", config),
        ("VERSION", "v1.0.0\n"),
        ("Cargo.toml", WORKSPACE),
        ("m/Cargo.toml", INHERITED),
        ("m/VERSION", "1.0.0\n"),
        ("n/Cargo.toml", PACKAGE),
        ("n/VERSION", "1.0.0\n"),
    ]);
    succeeds(repo.path(), &["bump", "--stable", "--yes"]);
    assert_eq!(released(repo.path(), "m/VERSION"), "2.0.0\n");
    // This bump does not use the entries of packages.
    assert_eq!(released(repo.path(), "VERSION"), "v1.0.0\n");
    assert_eq!(released(repo.path(), "n/VERSION"), "2.0.0\n");
}

/// The bump ignores packages outside monorepo mode, so the tag must check the file.
#[test]
fn an_entry_of_a_package_does_not_count_outside_a_monorepo() {
    let config = "[[packages]]\nname = \"a\"\npath = \".\"\n\
        [[packages.version_files]]\npath = \"VERSION\"\nregex = 'v(.+)'\n";
    let repo = repository(&[(".git-std.toml", config), ("VERSION", "1.0.0\n")]);
    let path = repo.path();
    succeeds(path, &["bump", "--no-tag"]);
    assert_eq!(released(path, "VERSION"), "1.1.0\n");
    std::fs::write(path.join("VERSION"), "9.9.9\n").unwrap();
    git(
        path,
        &["commit", "--quiet", "--all", "--amend", "--no-edit"],
    );
    let output = std_command(path, &["tag", "HEAD"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(text(&output.stderr).contains("found 9.9.9"), "{output:?}");
}

/// A comment in the manifest of a private crate can have any encoding.
#[test]
fn an_independent_member_can_have_a_manifest_that_is_not_utf8() {
    let repo = repository(&[
        ("Cargo.toml", WORKSPACE),
        ("m/VERSION", "0.3.0\n"),
        ("n/Cargo.toml", PACKAGE),
    ]);
    let path = repo.path();
    let manifest = b"# \xff\n[package]\nname = \"m\"\nversion = \"0.3.0\"\npublish = false\n";
    std::fs::write(path.join("m/Cargo.toml"), manifest).unwrap();
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", "feat: add m"]);
    succeeds(path, &["bump", "--no-tag"]);
    assert_eq!(released(path, "m/VERSION"), "0.3.0\n");
}

/// Such a bump changes no file.
#[cfg(unix)]
#[test]
fn a_symbolic_link_does_not_stop_a_bump_without_a_new_version() {
    let repo = repository(&[]);
    let path = repo.path();
    std::fs::write(path.join("target"), "1.1.0\n").unwrap();
    std::os::unix::fs::symlink("target", path.join("VERSION")).unwrap();
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", "docs: link"]);
    git(path, &["tag", "v1.1.0"]);
    let output = succeeds(path, &["bump"]);
    assert_eq!(git(path, &["tag", "--points-at", "HEAD"]), "v1.1.0\n");
    assert!(
        !text(&output.stderr).contains("symbolic link"),
        "{output:?}"
    );
}

/// Git does not track the files behind a link to a directory.
#[cfg(unix)]
#[test]
fn the_file_of_a_member_in_a_linked_directory_does_not_change() {
    let manifest = WORKSPACE.replace("\"m\"", "\"link\"");
    let repo = repository(&[
        ("Cargo.toml", &manifest),
        ("m/Cargo.toml", INHERITED),
        ("m/VERSION", "1.0.0\n"),
        ("n/Cargo.toml", PACKAGE),
    ]);
    let path = repo.path();
    std::os::unix::fs::symlink("m", path.join("link")).unwrap();
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", "feat: link"]);
    succeeds(path, &["bump"]);
    assert_eq!(released(path, "m/VERSION"), "1.0.0\n");
}
