//! Versions that `git std bump` writes in repositories with several Cargo
//! workspaces, forms of dependency entries, and the files that it reports.

mod monorepo_support;

use monorepo_support::{
    BOTH, CARGO_A, CARGO_B, bump, bump_output, cargo, git, repository, versions,
};

const ON_B: &str = "\n[dependencies]\nb = { path = \"../b\", version = \"2.0.0\" }\n";

/// A crate inherits its version from the nearest workspace.
#[test]
fn a_crate_of_another_workspace_keeps_its_version() {
    let root = "[workspace]\nmembers = [\"crates/*\"]\nexclude = [\"vendor\"]\nresolver = \"2\"\n\n\
        [workspace.package]\nversion = \"3.0.0\"\n";
    let vendor = "[workspace]\nmembers = [\"v\", \"w\"]\nresolver = \"2\"\n\n\
        [workspace.package]\nversion = \"0.3.0\"\n";
    let v = "[package]\nname = \"v\"\nversion.workspace = true\nedition = \"2021\"\n";
    let w = "[package]\nname = \"w\"\nversion.workspace = true\nedition = \"2021\"\n\n\
        [dependencies]\nv = { path = \"../v\", version = \"0.3.0\" }\n";
    let a = format!(
        "{CARGO_A}\n[dependencies]\nv = {{ path = \"../../vendor/v\", version = \"0.3.0\" }}\n"
    );
    for config in ["", "monorepo = true\n"] {
        let files = cargo(&[
            (".git-std.toml", config),
            ("Cargo.toml", root),
            ("crates/a/Cargo.toml", &a),
            ("vendor/Cargo.toml", vendor),
            ("vendor/v/Cargo.toml", v),
            ("vendor/v/src/lib.rs", ""),
            ("vendor/w/Cargo.toml", w),
            ("vendor/w/src/lib.rs", ""),
        ]);
        let repo = repository(&files, "feat!: change", &BOTH);

        bump(repo.path(), &[]);

        let entry = versions(repo.path(), "crates/a/Cargo.toml").pop().unwrap();
        assert!(
            entry.ends_with("version = \"0.3.0\" }"),
            "{config}: {entry}"
        );
        assert_eq!(git(repo.path(), &["show", "HEAD:vendor/w/Cargo.toml"]), w);
    }
}

/// The package is a workspace, and the root has no manifest.
#[test]
fn the_members_of_a_package_that_is_a_workspace_change() {
    let config = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"rust\"\n";
    for inherits in [false, true] {
        let version = if inherits {
            "version.workspace = true"
        } else {
            "version = \"1.0.0\""
        };
        let root = "[workspace]\nmembers = [\"x\", \"y\"]\nresolver = \"2\"\n\n\
            [workspace.package]\nversion = \"1.0.0\"\n";
        let x = format!("[package]\nname = \"x\"\n{version}\nedition = \"2021\"\n");
        let y = format!(
            "[package]\nname = \"y\"\n{version}\nedition = \"2021\"\n\n\
             [dependencies]\nx = {{ path = \"../x\", version = \"1.0.0\" }}\n"
        );
        let lock = "version = 4\n\n[[package]]\nname = \"x\"\nversion = \"1.0.0\"\n\n\
            [[package]]\nname = \"y\"\nversion = \"1.0.0\"\ndependencies = [\n \"x\",\n]\n";
        let files = [
            (".git-std.toml", config),
            ("rust/Cargo.toml", root),
            ("rust/Cargo.lock", lock),
            ("rust/x/Cargo.toml", &x),
            ("rust/x/src/lib.rs", ""),
            ("rust/y/Cargo.toml", &y),
            ("rust/y/src/lib.rs", ""),
        ];
        let repo = repository(&files, "feat!: change", &["rust/change"]);

        bump(repo.path(), &[]);

        let entry = versions(repo.path(), "rust/y/Cargo.toml").pop().unwrap();
        assert_eq!(
            entry, "x = { path = \"../x\", version = \"2.0.0\" }",
            "{inherits}"
        );
        let locked = versions(repo.path(), "rust/Cargo.lock");
        assert_eq!(locked, ["version = \"2.0.0\"", "version = \"2.0.0\""]);
    }
}

/// A crate outside the workspace has its own lock file.
#[test]
fn the_lock_file_of_an_excluded_crate_is_synced() {
    let root = "[workspace]\nmembers = [\"crates/*\"]\nexclude = [\"tool\"]\nresolver = \"2\"\n";
    let tool = format!(
        "[package]\nname = \"tool\"\nversion = \"0.1.0\"\nedition = \"2021\"\n{}",
        ON_B.replace("../b", "../crates/b")
    );
    let a = format!("{CARGO_A}\n[dev-dependencies]\ntool = {{ path = \"../../tool\" }}\n");
    let lock = "version = 4\n\n[[package]]\nname = \"b\"\nversion = \"2.0.0\"\n\n\
        [[package]]\nname = \"tool\"\nversion = \"0.1.0\"\ndependencies = [\n \"b\",\n]\n";
    let files = cargo(&[
        ("Cargo.toml", root),
        ("crates/a/Cargo.toml", &a),
        ("tool/Cargo.toml", &tool),
        ("tool/Cargo.lock", lock),
        ("tool/src/lib.rs", ""),
    ]);
    let repo = repository(&files, "feat!: change", &["crates/b/change"]);

    bump(repo.path(), &[]);

    let locked = versions(repo.path(), "tool/Cargo.lock");
    assert_eq!(locked, ["version = \"3.0.0\"", "version = \"0.1.0\""]);
    assert_eq!(git(repo.path(), &["status", "--porcelain"]), "");
}

#[test]
fn a_crate_that_git_ignores_stays() {
    let tool = format!(
        "[package]\nname = \"tool\"\nversion = \"0.1.0\"\nedition = \"2021\"\n{}",
        ON_B.replace("../b", "../crates/b")
    );
    let a = format!("{CARGO_A}\n[dev-dependencies]\ntool = {{ path = \"../../tool\" }}\n");
    let files = cargo(&[("crates/a/Cargo.toml", &a), (".gitignore", "/tool\n")]);
    let repo = repository(&files, "feat!: change", &["crates/b/change"]);
    let manifest = repo.path().join("tool/Cargo.toml");
    std::fs::create_dir_all(manifest.parent().unwrap()).unwrap();
    std::fs::write(&manifest, &tool).unwrap();

    bump(repo.path(), &[]);

    assert_eq!(std::fs::read_to_string(&manifest).unwrap(), tool);
    assert_eq!(
        git(repo.path(), &["tag", "--list", "b@*"]),
        "b@2.0.0\nb@3.0.0\n"
    );
}

/// Entries can have any form that TOML allows, and the rest of the file stays.
#[test]
fn every_form_of_an_entry_changes() {
    for entry in [
        "[dependencies.b]\npath = \"../b\"\nversion = \"2.0.0\" # kept\n",
        "[dependencies]\nb.path = \"../b\"\nb.version = \"2.0.0\"\n",
        "[dependencies]\nother = { package = \"b\", version = '2.0.0', path = \"../b\" }\n",
    ] {
        let a = format!("{CARGO_A}\n{entry}");
        let files = cargo(&[
            ("crates/a/Cargo.toml", &a),
            ("crates/b/Cargo.toml", CARGO_B),
        ]);
        let repo = repository(&files, "feat!: change", &BOTH);

        bump(repo.path(), &[]);

        let manifest = git(repo.path(), &["show", "HEAD:crates/a/Cargo.toml"]);
        let expected = entry
            .replace("'2.0.0'", "\"3.0.0\"")
            .replace("2.0.0", "3.0.0");
        assert!(manifest.ends_with(&expected), "{manifest}");
    }
}

/// `tool` gets no new version, but its dependency on `b` changes.
#[test]
fn the_reported_files_include_manifests_with_only_new_dependencies() {
    let tool = format!(
        "[package]\nname = \"tool\"\nversion = \"0.1.0\"\nedition = \"2021\"\npublish = false\n{}",
        ON_B.replace("2.0.0", "3.0.0")
    );
    let b = CARGO_B.replace("2.0.0", "3.0.0");
    let files = cargo(&[
        (".git-std.toml", ""),
        ("crates/b/Cargo.toml", &b),
        ("crates/tool/Cargo.toml", &tool),
        ("crates/tool/src/lib.rs", ""),
    ]);
    let repo = repository(&files, "feat!: change", &BOTH);
    let updated = |args: &[&str]| {
        let output = bump_output(repo.path(), args);
        let document: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let files = document["updated_files"].as_array().unwrap().iter();
        let mut paths: Vec<_> = files
            .map(|f| f["path"].as_str().unwrap().to_string())
            .collect();
        paths.sort();
        paths
    };

    let printed = bump(repo.path(), &["--dry-run"]);
    assert!(printed.contains("crates/tool/Cargo.toml"), "{printed}");
    let planned = updated(&["--dry-run", "--format", "json"]);
    assert!(
        planned.contains(&"crates/tool/Cargo.toml".to_string()),
        "{planned:?}"
    );
    let written = updated(&["--format", "json"]);
    for manifest in ["crates/b/Cargo.toml", "crates/tool/Cargo.toml"] {
        assert!(written.contains(&manifest.to_string()), "{written:?}");
    }
}

/// The version of a crate with `publish = false` does not change here.
#[test]
fn a_kept_requirement_on_an_unchanged_crate_gives_no_warning() {
    let root = "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"2\"\n\n\
        [workspace.dependencies]\nb = { path = \"crates/b\", version = \">=2, <3\" }\n";
    let b = format!("{CARGO_B}publish = false\n");
    let files = cargo(&[
        (".git-std.toml", ""),
        ("Cargo.toml", root),
        ("crates/b/Cargo.toml", &b),
    ]);
    let repo = repository(&files, "feat!: change", &BOTH);

    let printed = bump(repo.path(), &[]);

    assert!(!printed.contains("does not match"), "{printed}");
}

/// The workspace `tools` gets no new version, but its shared list names `b`.
#[test]
fn the_shared_list_of_an_unchanged_workspace_changes() {
    let config = "monorepo = true\n[[packages]]\nname = \"b\"\npath = \"crates/b\"\n\
        [[packages]]\nname = \"a\"\npath = \"tools\"\n";
    let tools = "[workspace]\nmembers = [\"x\"]\nresolver = \"2\"\n\n\
        [workspace.dependencies]\nb = { path = \"../crates/b\", version = \"=2.0.0\" }\n";
    let x = "[package]\nname = \"x\"\nversion = \"1.0.0\"\nedition = \"2021\"\n\n\
        [dependencies]\nb = { workspace = true }\n";
    let files = [
        (".git-std.toml", config),
        ("crates/b/Cargo.toml", CARGO_B),
        ("crates/b/src/lib.rs", ""),
        ("tools/Cargo.toml", tools),
        ("tools/x/Cargo.toml", x),
        ("tools/x/src/lib.rs", ""),
    ];
    let repo = repository(&files, "feat!: change", &["crates/b/change"]);

    bump(repo.path(), &["--package", "b"]);

    let entry = versions(repo.path(), "tools/Cargo.toml").pop().unwrap();
    assert_eq!(
        entry,
        "b = { path = \"../crates/b\", version = \"=3.0.0\" }"
    );
}

/// An entry in this form is not updated, so the user must know about it.
#[test]
fn a_shared_table_in_an_unchanged_workspace_gives_a_warning() {
    let config = "monorepo = true\n[[packages]]\nname = \"b\"\npath = \"crates/b\"\n\
        [[packages]]\nname = \"a\"\npath = \"tools\"\n";
    let tools = "[workspace]\nmembers = []\n\n\
        [workspace.dependencies.b]\npath = \"../crates/b\"\nversion = \"2.0.0\"\n";
    let files = [
        (".git-std.toml", config),
        ("crates/b/Cargo.toml", CARGO_B),
        ("crates/b/src/lib.rs", ""),
        ("tools/Cargo.toml", tools),
    ];
    let repo = repository(&files, "feat!: change", &["crates/b/change"]);

    let printed = bump(repo.path(), &["--package", "b"]);

    let warning = "tools/Cargo.toml: the requirement \"2.0.0\" for b does not match 3.0.0";
    assert!(printed.contains(warning), "{printed}");
    assert_eq!(git(repo.path(), &["show", "HEAD:tools/Cargo.toml"]), tools);
}

/// `a` names only `v`, but `w` is a member of the same workspace.
#[test]
fn the_other_members_of_the_workspace_of_a_reached_crate_change() {
    let root = "[workspace]\nmembers = [\"crates/*\"]\nexclude = [\"vendor\"]\nresolver = \"2\"\n";
    let v = "[package]\nname = \"v\"\nversion = \"0.3.0\"\nedition = \"2021\"\n";
    let named = format!("{v}workspace = \"../ws\"\n");
    let w = "[package]\nname = \"w\"\nversion = \"0.3.0\"\nedition = \"2021\"\n\n\
        [dependencies]\nb = { path = \"../../crates/b\", version = \"2.0.0\" }\n";
    let a = format!("{CARGO_A}\n[dev-dependencies]\nv = {{ path = \"../../vendor/v\" }}\n");
    for (workspace, members, v) in [
        ("vendor/Cargo.toml", "[\"v\", \"w\"]", v),
        ("vendor/ws/Cargo.toml", "[\"../v\", \"../w\"]", &named),
    ] {
        let vendor = format!("[workspace]\nmembers = {members}\nresolver = \"2\"\n");
        let files = cargo(&[
            ("Cargo.toml", root),
            ("crates/a/Cargo.toml", &a),
            (workspace, &vendor),
            ("vendor/v/Cargo.toml", v),
            ("vendor/v/src/lib.rs", ""),
            ("vendor/w/Cargo.toml", w),
            ("vendor/w/src/lib.rs", ""),
        ]);
        let repo = repository(&files, "feat!: change", &["crates/b/change"]);

        bump(repo.path(), &[]);

        let entry = versions(repo.path(), "vendor/w/Cargo.toml").pop().unwrap();
        assert!(
            entry.ends_with("version = \"3.0.0\" }"),
            "{workspace}: {entry}"
        );
    }
}

/// The root manifest has the root version, whatever the tag of the package.
#[test]
fn the_shared_entry_of_a_package_in_the_root_gets_the_root_version() {
    let config = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \".\"\n";
    let root = "[package]\nname = \"top\"\nversion = \"3.0.0\"\nedition = \"2021\"\n\n\
        [workspace]\nmembers = [\"crates/b\"]\n\n\
        [workspace.dependencies]\ntop = { path = \".\", version = \"3.0.0\" }\n";
    let files = [
        (".git-std.toml", config),
        ("Cargo.toml", root),
        ("src/lib.rs", ""),
        ("crates/b/Cargo.toml", CARGO_B),
        ("crates/b/src/lib.rs", ""),
    ];
    let repo = repository(&files, "feat!: change", &["change"]);

    bump(repo.path(), &[]);

    let expected = [
        "version = \"4.0.0\"",
        "top = { path = \".\", version = \"4.0.0\" }",
    ];
    assert_eq!(versions(repo.path(), "Cargo.toml"), expected);
}

#[test]
fn a_dry_run_names_the_nested_lock_files() {
    let root = "[workspace]\nmembers = [\"crates/*\"]\nexclude = [\"tool\"]\nresolver = \"2\"\n";
    let a = format!("{CARGO_A}\n[dev-dependencies]\ntool = {{ path = \"../../tool\" }}\n");
    let tool = "[package]\nname = \"tool\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
        [dependencies]\nb = { path = \"../crates/b\", version = \"2.0.0\" }\n";
    let files = cargo(&[
        (".git-std.toml", ""),
        ("Cargo.toml", root),
        ("crates/a/Cargo.toml", &a),
        ("tool/Cargo.toml", tool),
        ("tool/Cargo.lock", "version = 4\n"),
        ("tool/src/lib.rs", ""),
    ]);
    let repo = repository(&files, "feat!: change", &BOTH);

    let printed = bump(repo.path(), &["--dry-run"]);

    let synced = printed.lines().filter(|line| line.contains("Would sync:"));
    let names: Vec<_> = synced.filter_map(|l| l.split_whitespace().last()).collect();
    assert_eq!(names, ["Cargo.lock", "tool/Cargo.lock"], "{printed}");
}
