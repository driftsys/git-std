//! Versions that `git std bump` writes into `[workspace.dependencies]`.

mod monorepo_support;

use monorepo_support::{BOTH, CARGO_B, CARGO_ROOT, bump, cargo, git, repository, versions};

/// The root manifest does not change here, but the lock file must.
#[test]
fn the_lock_file_is_synced_without_dependency_entries() {
    let root = CARGO_ROOT.split("[workspace.dependencies]").next().unwrap();
    let files = cargo(&[("Cargo.toml", root)]);
    let repo = repository(&files, "feat: add", &BOTH);
    let path = repo.path();

    bump(path, &[]);

    let locked = versions(path, "Cargo.lock");
    assert_eq!(locked, ["version = \"1.1.0\"", "version = \"2.1.0\""]);
    assert_eq!(git(path, &["status", "--porcelain"]), "");
}

/// A calver package gets a version for any commit, the root does not.
#[test]
fn dependency_entries_change_without_a_new_root_version() {
    let config = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"crates/a\"\n\
        scheme = \"calver\"\n";
    let files = cargo(&[(".git-std.toml", config)]);
    let repo = repository(&files, "chore: change", &BOTH);
    let path = repo.path();

    bump(path, &[]);

    assert_eq!(git(path, &["tag", "--list", "v*"]), "v3.0.0\n");
    let version = versions(path, "crates/a/Cargo.toml").remove(0);
    assert_ne!(version, "version = \"1.0.0\"");
    assert_eq!(
        versions(path, "Cargo.toml"),
        [
            format!("a = {{ path = \"crates/a\", {version} }}"),
            "b = { path = \"crates/b\", version = \"2.0.0\" }".to_string()
        ]
    );
}

#[test]
fn a_dependency_entry_without_a_version_gives_no_warning() {
    let root = CARGO_ROOT.replace(", version = \"1.0.0\"", "");
    let files = cargo(&[("Cargo.toml", &root)]);
    let repo = repository(&files, "feat: add", &BOTH);

    let printed = bump(repo.path(), &[]);

    assert!(!printed.contains("version not updated"), "{printed}");
    assert_eq!(
        versions(repo.path(), "Cargo.toml"),
        ["b = { path = \"crates/b\", version = \"2.1.0\" }"]
    );
}

#[test]
fn the_entry_of_a_crate_outside_the_workspace_does_not_change() {
    let entry = "v = { path = \"vendor/v\", version = \"0.4.0\" }";
    let root =
        format!("{CARGO_ROOT}{entry}\n").replace("resolver", "exclude = [\"vendor\"]\nresolver");
    let files = cargo(&[
        ("Cargo.toml", &root),
        (
            "vendor/v/Cargo.toml",
            "[package]\nname = \"v\"\nversion = \"0.4.0\"\n",
        ),
    ]);
    let repo = repository(&files, "feat: add", &BOTH);

    bump(repo.path(), &[]);

    assert_eq!(versions(repo.path(), "Cargo.toml")[2], entry);
}

/// The entry of an inheriting package changes exactly when the root does,
/// whether or not the package gets a new version.
#[test]
fn the_entry_of_an_inheriting_package_follows_only_the_root() {
    let config = "monorepo = true\n[[packages]]\nname = \"b\"\npath = \"crates/b\"\n\
        scheme = \"calver\"\n";
    let root = CARGO_ROOT.replace("\"2.0.0\"", "\"3.0.0\"")
        + "\n[workspace.package]\nversion = \"3.0.0\"\n";
    let b = CARGO_B.replace("version = \"2.0.0\"", "version.workspace = true");
    let files = cargo(&[
        (".git-std.toml", config),
        ("Cargo.toml", &root),
        ("crates/b/Cargo.toml", &b),
    ]);
    let cases = [
        ("feat: add", "README.md", "3.1.0"),
        ("chore: change", "crates/b/change", "3.0.0"),
    ];
    for (commit, changed, version) in cases {
        let repo = repository(&files, commit, &[changed]);

        bump(repo.path(), &[]);

        let entries = versions(repo.path(), "Cargo.toml");
        let b = format!("b = {{ path = \"crates/b\", version = \"{version}\" }}");
        assert_eq!(entries[1], b, "{commit}");
        assert_eq!(entries[2], format!("version = \"{version}\""), "{commit}");
    }
}

/// The bump changes only the version in `[package]` of this root manifest, so
/// the inherited version stays.
#[test]
fn the_entry_of_an_inheriting_package_keeps_an_unchanged_version() {
    let root = CARGO_ROOT.replace("\"2.0.0\"", "\"2.5.0\"")
        + "\n[workspace.package]\nversion = \"2.5.0\"\n\n\
           [package]\nname = \"r\"\nversion = \"3.0.0\"\nedition = \"2021\"\n";
    let b = CARGO_B.replace("version = \"2.0.0\"", "version.workspace = true");
    let files = cargo(&[
        ("Cargo.toml", &root),
        ("src/lib.rs", ""),
        ("crates/b/Cargo.toml", &b),
    ]);
    let repo = repository(&files, "feat: add", &BOTH);

    bump(repo.path(), &[]);

    let b = "b = { path = \"crates/b\", version = \"2.5.0\" }";
    let written = versions(repo.path(), "Cargo.toml");
    assert_eq!(
        written[1..],
        [b, "version = \"2.5.0\"", "version = \"3.1.0\""]
    );
}

/// Cargo finds the members through the path dependencies here.
#[test]
fn entries_change_in_a_workspace_without_a_list_of_members() {
    let root = CARGO_ROOT.replace("members = [\"crates/*\"]\n", "")
        + "\n[package]\nname = \"r\"\nversion = \"3.0.0\"\nedition = \"2021\"\n\n\
           [dependencies]\na.workspace = true\nb.workspace = true\n";
    let files = cargo(&[("Cargo.toml", &root), ("src/lib.rs", "")]);
    let repo = repository(&files, "feat: add", &BOTH);

    bump(repo.path(), &[]);

    assert_eq!(
        versions(repo.path(), "Cargo.toml"),
        [
            "a = { path = \"crates/a\", version = \"1.1.0\" }",
            "b = { path = \"crates/b\", version = \"2.1.0\" }",
            "version = \"3.1.0\""
        ]
    );
}

#[test]
fn a_dependency_path_can_have_another_spelling() {
    let root = CARGO_ROOT.replace("path = \"crates/a\"", "path = \"crates/b/../a\"");
    let repo = repository(&cargo(&[("Cargo.toml", &root)]), "feat: add", &BOTH);

    bump(repo.path(), &[]);

    let entries = versions(repo.path(), "Cargo.toml");
    let a = "a = { path = \"crates/b/../a\", version = \"1.1.0\" }";
    assert_eq!(entries[0], a);

    // The same for a member that is not a package.
    let config = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"crates/a\"\n";
    let root = CARGO_ROOT.replace("path = \"crates/b\"", "path = \"crates/a/../b\"");
    let files = cargo(&[(".git-std.toml", config), ("Cargo.toml", &root)]);
    let repo = repository(&files, "feat: add", &BOTH);

    bump(repo.path(), &[]);

    let entries = versions(repo.path(), "Cargo.toml");
    let b = "b = { path = \"crates/a/../b\", version = \"3.1.0\" }";
    assert_eq!(entries[1], b);
}

/// Without `monorepo`, all local entries get the new version, also those of
/// crates that the bump does not write.
#[test]
fn a_single_package_bump_writes_all_local_entries() {
    let b = format!("{CARGO_B}publish = false\n");
    let files = cargo(&[(".git-std.toml", ""), ("crates/b/Cargo.toml", &b)]);
    let repo = repository(&files, "feat: add", &BOTH);

    bump(repo.path(), &[]);

    assert_eq!(
        versions(repo.path(), "Cargo.toml"),
        [
            "a = { path = \"crates/a\", version = \"3.1.0\" }",
            "b = { path = \"crates/b\", version = \"3.1.0\" }"
        ]
    );
}

/// What the output says about the root manifest.
fn root_lines(printed: &str) -> Vec<&str> {
    printed
        .lines()
        .filter_map(|line| line.trim().strip_prefix("Cargo.toml "))
        .map(str::trim)
        .collect()
}

#[test]
fn the_output_names_the_versions_that_are_written() {
    // An entry in this form is not updated.
    let table = "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"2\"\n\n\
        [workspace.dependencies.a]\npath = \"crates/a\"\nversion = \"1.0.0\"\n";
    let repo = repository(&cargo(&[("Cargo.toml", table)]), "feat: add", &BOTH);
    let printed = bump(repo.path(), &[]);
    assert!(printed.contains("a: version not updated"), "{printed}");
    assert!(printed.contains("a = { version = \"1.1.0\""), "{printed}");

    // Only the entries change in this root manifest, not to the root version.
    for (commit, config) in [
        ("feat: add", ""),
        ("chore: change", "scheme = \"calver\"\n"),
    ] {
        let config =
            format!("monorepo = true\n[[packages]]\nname = \"a\"\npath = \"crates/a\"\n{config}");
        let files = cargo(&[(".git-std.toml", &config)]);
        let repo = repository(&files, commit, &["crates/a/change"]);
        let printed = bump(repo.path(), &[]);
        assert_eq!(
            root_lines(&printed),
            ["[workspace.dependencies] updated"],
            "{commit}"
        );
        let repo = repository(&files, commit, &["crates/a/change"]);
        let printed = bump(repo.path(), &["--format", "json"]);
        assert!(!printed.contains("updated"), "{commit}: {printed}");
    }

    // This root manifest has a version, so its change is shown, only once.
    let root = format!("{CARGO_ROOT}\n[workspace.package]\nversion = \"3.0.0\"\n");
    let repo = repository(&cargo(&[("Cargo.toml", &root)]), "feat: add", &BOTH);
    let printed = bump(repo.path(), &[]);
    assert_eq!(root_lines(&printed), ["3.0.0 \u{2192} 3.1.0"]);
}

/// The root manifest with `requirement` in the entry for `b`.
fn root_with(requirement: &str) -> String {
    CARGO_ROOT.replace("\"2.0.0\"", &format!("\"{requirement}\""))
}

/// The configurations with and without a new root version in the bump.
const MODES: [&str; 3] = [
    "",
    "monorepo = true\n",
    "monorepo = true\n[[packages]]\nname = \"b\"\npath = \"crates/b\"\nscheme = \"calver\"\n",
];

#[test]
fn a_leading_operator_stays_in_the_shared_list() {
    for config in MODES {
        for operator in ["=", "^", "~"] {
            let root = root_with(&format!("{operator}2.0.0"));
            let files = cargo(&[(".git-std.toml", config), ("Cargo.toml", &root)]);
            let commit = if config.contains("calver") {
                "chore: change"
            } else {
                "feat!: change"
            };
            let repo = repository(&files, commit, &BOTH);

            bump(repo.path(), &[]);

            let version = versions(repo.path(), "crates/b/Cargo.toml").remove(0);
            assert_ne!(version, "version = \"2.0.0\"");
            let version = version.replace("= \"", &format!("= \"{operator}"));
            let entry = versions(repo.path(), "Cargo.toml").remove(1);
            assert_eq!(
                entry,
                format!("b = {{ path = \"crates/b\", {version} }}"),
                "{config}"
            );
        }
    }
}

#[test]
fn a_requirement_with_several_conditions_stays_in_the_shared_list() {
    for config in MODES {
        for (requirement, has_warning) in [(">=2, <9999", false), (">=2, <2.1", true)] {
            let root = root_with(requirement);
            let files = cargo(&[(".git-std.toml", config), ("Cargo.toml", &root)]);
            let commit = if config.contains("calver") {
                "chore: change"
            } else {
                "feat!: change"
            };
            let repo = repository(&files, commit, &BOTH);

            let printed = bump(repo.path(), &[]);

            let entry = versions(repo.path(), "Cargo.toml").remove(1);
            let expected = format!("b = {{ path = \"crates/b\", version = \"{requirement}\" }}");
            assert_eq!(entry, expected, "{config}");
            let warning =
                format!("Cargo.toml: the requirement \"{requirement}\" for b does not match ");
            assert_eq!(
                printed.matches(&warning).count(),
                usize::from(has_warning),
                "{printed}"
            );
            assert!(!printed.contains("version not updated"), "{printed}");
        }
    }
}
