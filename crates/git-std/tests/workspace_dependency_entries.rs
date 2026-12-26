//! The entries in `[workspace.dependencies]` have the versions of the crates, so Cargo
//! can load the release.

mod version_file_support;
use version_file_support::*;

const VENDORED: &str = "[package]\nname = \"vendored\"\nversion = \"1.0.0\"\n";
const A: &str = "[package]\nname = \"a\"\nversion = \"1.0.0\"\n";

fn workspace(members: &str, exclude: &str) -> String {
    format!("[workspace]\nmembers = [{members}]\nexclude = [{exclude}]\n")
}

#[test]
fn the_entry_of_a_crate_changes_only_with_its_version() {
    let root = format!(
        "{}\n[workspace.package]\nversion = \"1.0.0\"\npublish = false\n[workspace.dependencies]\n\
        a = {{ path = \"crates/a\", version = \"1.0.0\" }}\n\
        i = {{ path = \"crates/i\", version = \"1.0.0\" }}\n\
        p = {{ path = \"crates/p\", version = \"0.3.0\" }}\n\
        l = {{ path = \"crates/l\", version = \"0.4.0\" }}\n\
        vendored = {{ path = \"crates/vendored\", version = \"1.0.0\" }}\n",
        workspace("\"crates/*\"", "\"crates/vendored\"")
    );
    let l = "[package]\nname = \"l\"\nversion = \"0.4.0\"\npublish = false\n";
    let config =
        "[[version_files]]\npath = \"crates/l/Cargo.toml\"\nregex = 'version = \"(.+)\"'\n";
    for monorepo in ["", "monorepo = true\n"] {
        let config = format!("{monorepo}{config}");
        let repo = repository(&[
            (
                ".git-std.toml",
                if monorepo.is_empty() {
                    &config
                } else {
                    monorepo
                },
            ),
            ("Cargo.toml", &root),
            ("crates/a/Cargo.toml", A),
            ("crates/a/src/lib.rs", ""),
            (
                "crates/i/Cargo.toml",
                "[package]\nname = \"i\"\nversion.workspace = true\n",
            ),
            ("crates/i/src/lib.rs", ""),
            ("crates/l/Cargo.toml", l),
            ("crates/l/src/lib.rs", ""),
            (
                "crates/p/Cargo.toml",
                "[package]\nname = \"p\"\nversion = \"0.3.0\"\npublish.workspace = true\n",
            ),
            ("crates/p/src/lib.rs", ""),
            ("crates/vendored/Cargo.toml", VENDORED),
            ("crates/vendored/src/lib.rs", ""),
        ]);
        let plan = succeeds(repo.path(), &["bump", "--dry-run", "--format", "json"]);
        succeeds(repo.path(), &["bump"]);
        for name in ["a", "i", "l", "p", "vendored"] {
            let manifest = released(repo.path(), &format!("crates/{name}/Cargo.toml"));
            let version = if manifest.contains("version = \"") {
                manifest
                    .split("version = \"")
                    .nth(1)
                    .unwrap()
                    .split('"')
                    .next()
                    .unwrap()
            } else {
                "1.1.0"
            };
            let entry = format!("{name} = {{ path = \"crates/{name}\", version = \"{version}\" }}");
            let root = released(repo.path(), "Cargo.toml");
            assert!(root.contains(&entry), "{monorepo}{entry}: {root}");
        }
        if monorepo.is_empty() {
            let version = released(repo.path(), "crates/l/Cargo.toml");
            assert!(version.contains("1.1.0"), "{version}");
            assert_exact_hash(repo.path(), &plan.stdout, "Cargo.toml");
        }
    }
}

/// The rest of the file does not change, so the plan has the exact result.
#[test]
fn only_the_version_in_an_entry_changes() {
    for (entry, line_end) in [
        (
            "a    =    { path = \"crates/a\", version = \"1.0.0\" }",
            "\n",
        ),
        (
            "a = { version=\"1.0.0\",path = \"crates/a\" }  # text  ",
            "\n",
        ),
        ("a = { path = \"crates/a\", version = \"1.0.0\" }", "\r\n"),
    ] {
        let root = format!(
            "{}[workspace.dependencies]\n{entry}\n",
            workspace("\"crates/*\"", "")
        );
        let root = root.replace('\n', line_end);
        let repo = repository(&[("Cargo.toml", &root), ("crates/a/Cargo.toml", A)]);
        git(repo.path(), &["config", "core.autocrlf", "false"]);
        let plan = succeeds(repo.path(), &["bump", "--dry-run", "--format", "json"]);
        succeeds(repo.path(), &["bump"]);
        let updated = std::fs::read_to_string(repo.path().join("Cargo.toml")).unwrap();
        assert_eq!(updated, root.replace("1.0.0", "1.1.0"));
        assert_exact_hash(repo.path(), &plan.stdout, "Cargo.toml");
    }
}

/// The entry in `version_files` changes another field, so the version stays.
#[test]
fn a_custom_field_does_not_change_the_entry() {
    let root = format!(
        "{}[workspace.package]\nversion = \"1.0.0\"\n[workspace.dependencies]\n\
        l = {{ path = \"crates/l\", version = \"0.4.0\" }}\n",
        workspace("\"crates/*\"", "")
    );
    let l = "[package]\nname = \"l\"\nversion = \"0.4.0\"\npublish = false\n\
        [package.metadata]\nrelease = \"1.0.0\"\n";
    let config =
        "[[version_files]]\npath = \"crates/l/Cargo.toml\"\nregex = 'release = \"(.+)\"'\n";
    let repo = repository(&[
        (".git-std.toml", config),
        ("Cargo.toml", &root),
        ("crates/l/Cargo.toml", l),
    ]);
    let plan = succeeds(repo.path(), &["bump", "--dry-run", "--format", "json"]);
    succeeds(repo.path(), &["bump"]);
    assert!(released(repo.path(), "Cargo.toml").contains("version = \"0.4.0\""));
    assert_eq!(
        released(repo.path(), "crates/l/Cargo.toml"),
        l.replace("1.0.0", "1.1.0")
    );
    for file in ["Cargo.toml", "crates/l/Cargo.toml"] {
        assert_exact_hash(repo.path(), &plan.stdout, file);
    }
}

/// The built-in update and an entry in `version_files` both change the root manifest.
#[test]
fn the_plan_has_the_hash_of_a_manifest_that_two_updates_change() {
    let root = format!("{A}[package.metadata]\nrelease = \"1.0.0\"\n");
    let config = "[[version_files]]\npath = \"Cargo.toml\"\nregex = 'release = \"(.+)\"'\n";
    let repo = repository(&[
        (".git-std.toml", config),
        ("Cargo.toml", &root),
        ("src/lib.rs", ""),
    ]);
    let plan = succeeds(repo.path(), &["bump", "--dry-run", "--format", "json"]);
    succeeds(repo.path(), &["bump"]);
    assert_eq!(
        released(repo.path(), "Cargo.toml"),
        root.replace("1.0.0", "1.1.0")
    );
    assert_exact_hash(repo.path(), &plan.stdout, "Cargo.toml");
}

/// The dry run and the bump name an entry that must be updated by hand.
#[test]
fn an_entry_in_a_table_gives_a_warning() {
    let root = format!(
        "{}[workspace.dependencies.a]\npath = \"crates/a\"\nversion = \"1.0.0\"\n",
        workspace("\"crates/*\"", "")
    );
    let private = format!("{A}publish = false\n");
    let config =
        "[[version_files]]\npath = \"crates/a/Cargo.toml\"\nregex = 'version = \"(.+)\"'\n";
    for (config, a) in [("", A), (config, &private)] {
        let repo = repository(&[
            (".git-std.toml", config),
            ("Cargo.toml", &root),
            ("crates/a/Cargo.toml", a),
        ]);
        for args in [&["bump", "--dry-run"][..], &["bump"]] {
            let error = text(&succeeds(repo.path(), args).stderr);
            assert_eq!(
                error.matches("a: version not updated").count(),
                1,
                "{args:?}: {error}"
            );
            assert!(error.contains("a = { version = \"1.1.0\""), "{error}");
        }
    }
}
