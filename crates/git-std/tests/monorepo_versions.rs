//! Versions that `git std bump` writes in monorepo mode, when the root and the
//! packages have different versions.

mod monorepo_support;

use monorepo_support::{
    BOTH, CARGO_A, CARGO_B, CARGO_ROOT, bump, cargo, git, repository, versions,
};

#[test]
fn each_package_gets_the_version_of_its_tag() {
    let repo = repository(&cargo(&[]), "feat: add", &BOTH);
    let path = repo.path();

    bump(path, &[]);

    let tags = git(path, &["tag", "--points-at", "HEAD"]);
    assert_eq!(tags, "a@1.1.0\nb@2.1.0\nv3.1.0\n");
    let (a, b) = ("version = \"1.1.0\"", "version = \"2.1.0\"");
    assert_eq!(versions(path, "crates/a/Cargo.toml"), [a]);
    assert_eq!(versions(path, "crates/b/Cargo.toml"), [b]);
    assert_eq!(versions(path, "Cargo.lock"), [a, b]);
    assert_eq!(
        versions(path, "Cargo.toml"),
        [
            "a = { path = \"crates/a\", version = \"1.1.0\" }",
            "b = { path = \"crates/b\", version = \"2.1.0\" }"
        ]
    );
    assert_eq!(git(path, &["status", "--porcelain"]), "");
}

#[test]
fn a_package_without_a_new_version_keeps_its_version() {
    let cases: [(&[&str], &[&str], &str, &str); 3] = [
        (&["README.md"], &[], "1.0.0", "2.0.0"),
        (&["crates/a/change"], &[], "1.1.0", "2.0.0"),
        (&BOTH, &["--package", "b"], "1.0.0", "2.1.0"),
    ];
    for (changed, args, a, b) in cases {
        let repo = repository(&cargo(&[]), "feat: add", changed);
        let path = repo.path();

        bump(path, args);

        assert_eq!(git(path, &["tag", "--list", "v3.1.0"]), "v3.1.0\n");
        for (name, version) in [("a", a), ("b", b)] {
            let line = format!("version = \"{version}\"");
            let manifest = format!("crates/{name}/Cargo.toml");
            assert_eq!(versions(path, &manifest), [line.as_str()], "{changed:?}");
            let entry = format!("{name} = {{ path = \"crates/{name}\", {line} }}");
            let root = versions(path, "Cargo.toml");
            assert!(root.contains(&entry), "{changed:?}: {root:?}");
        }
    }
}

#[test]
fn a_package_that_inherits_its_version_follows_the_root() {
    let root = CARGO_ROOT.replace("\"2.0.0\"", "\"3.0.0\"")
        + "\n[workspace.package]\nversion = \"3.0.0\"\n";
    let b = CARGO_B.replace("version = \"2.0.0\"", "version.workspace = true");
    let files = cargo(&[("Cargo.toml", &root), ("crates/b/Cargo.toml", &b)]);
    let repo = repository(&files, "feat: add", &BOTH);
    let path = repo.path();

    bump(path, &[]);

    let inherited = versions(path, "crates/b/Cargo.toml");
    assert_eq!(inherited, ["version.workspace = true"]);
    assert_eq!(
        versions(path, "Cargo.toml"),
        [
            "a = { path = \"crates/a\", version = \"1.1.0\" }",
            "b = { path = \"crates/b\", version = \"3.1.0\" }",
            "version = \"3.1.0\""
        ]
    );
}

/// Only `a` is listed in `[[packages]]`, so nothing else gives `b` a version.
#[test]
fn a_member_that_is_not_a_package_follows_the_root() {
    let config = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"./crates/a\"\n";
    let files = cargo(&[(".git-std.toml", config)]);
    let repo = repository(&files, "feat: add", &BOTH);
    let path = repo.path();

    bump(path, &[]);

    let a = versions(path, "crates/a/Cargo.toml");
    assert_eq!(a, ["version = \"1.1.0\""]);
    let b = versions(path, "crates/b/Cargo.toml");
    assert_eq!(b, ["version = \"3.1.0\""]);
    assert_eq!(
        versions(path, "Cargo.toml"),
        [
            "a = { path = \"crates/a\", version = \"1.1.0\" }",
            "b = { path = \"crates/b\", version = \"3.1.0\" }"
        ]
    );
}

/// A member that keeps its version keeps its dependency entry too.
#[test]
fn an_unpublished_member_that_is_not_a_package_keeps_its_version() {
    let config = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"crates/a\"\n";
    let b = format!("{CARGO_B}publish = false\n");
    let files = cargo(&[(".git-std.toml", config), ("crates/b/Cargo.toml", &b)]);
    let repo = repository(&files, "feat!: change", &BOTH);

    bump(repo.path(), &[]);

    let manifest = versions(repo.path(), "crates/b/Cargo.toml");
    assert_eq!(manifest, ["version = \"2.0.0\""]);
    assert_eq!(
        versions(repo.path(), "Cargo.toml"),
        [
            "a = { path = \"crates/a\", version = \"2.0.0\" }",
            "b = { path = \"crates/b\", version = \"2.0.0\" }"
        ]
    );
}

/// The root of the repository can be a package too. Its bump must not change
/// the other packages.
#[test]
fn a_package_in_the_repository_root_leaves_the_others_alone() {
    let config = "monorepo = true\n[[packages]]\nname = \"r\"\npath = \".\"\n\
        [[packages]]\nname = \"a\"\npath = \"crates/a\"\n\
        [[packages]]\nname = \"b\"\npath = \"crates/b\"\n";
    let files = cargo(&[(".git-std.toml", config)]);
    let repo = repository(&files, "feat: add", &["crates/a/change"]);

    bump(repo.path(), &[]);

    let b = versions(repo.path(), "crates/b/Cargo.toml");
    assert_eq!(b, ["version = \"2.0.0\""]);
    let entries = versions(repo.path(), "Cargo.toml");
    let entry = "b = { path = \"crates/b\", version = \"2.0.0\" }";
    assert_eq!(entries[1], entry);
}

/// Without `monorepo`, a `VERSION` file is used if no manifest gets the version.
#[test]
fn a_single_package_bump_still_falls_back_to_a_version_file() {
    let unpublished = |manifest: &str| format!("{manifest}publish = false\n");
    let (a, b) = (unpublished(CARGO_A), unpublished(CARGO_B));
    let files = cargo(&[
        (".git-std.toml", ""),
        ("Cargo.toml", "[workspace]\nmembers = [\"crates/*\"]\n"),
        ("crates/a/Cargo.toml", &a),
        ("crates/b/Cargo.toml", &b),
        ("VERSION", "3.0.0\n"),
    ]);
    let repo = repository(&files, "feat: add", &BOTH);

    bump(repo.path(), &[]);

    let released = git(repo.path(), &["show", "v3.1.0:VERSION"]);
    assert_eq!(released.trim(), "3.1.0");
}

#[test]
fn npm_and_deno_packages_get_the_version_of_their_tag() {
    for (manifest, members) in [("package.json", "workspaces"), ("deno.json", "workspace")] {
        let root = format!(
            "{{\n  \"name\": \"root\",\n  \"version\": \"3.0.0\",\n  \
             \"{members}\": [\"./crates/a\", \"./crates/b\"]\n}}\n"
        );
        let package = |name: &str, version: &str| {
            format!("{{\n  \"name\": \"{name}\",\n  \"version\": \"{version}\"\n}}\n")
        };
        let (a, b) = (package("a", "1.0.0"), package("b", "2.0.0"));
        let names = [
            manifest.to_string(),
            format!("crates/a/{manifest}"),
            format!("crates/b/{manifest}"),
        ];
        let files = [(&*names[0], &*root), (&*names[1], &*a), (&*names[2], &*b)];
        let repo = repository(&files, "feat: add", &["crates/a/change"]);

        bump(repo.path(), &[]);

        for (name, version) in names.iter().zip(["3.1.0", "1.1.0", "2.0.0"]) {
            let line = format!("\"version\": \"{version}\"");
            assert_eq!(versions(repo.path(), name), [line], "{name}");
        }
    }
}

/// Files of a Deno workspace with `entries`, and the packages `a` and `b`.
fn deno(entries: &str) -> [(&'static str, String); 3] {
    let member = |name: &str, version: &str| {
        format!("{{\n  \"name\": \"{name}\",\n  \"version\": \"{version}\"\n}}\n")
    };
    let root = format!("{{\n  \"version\": \"3.0.0\",\n  \"workspace\": {entries}\n}}\n");
    [
        ("deno.json", root),
        ("packages/a/deno.json", member("a", "1.0.0")),
        ("packages/b/deno.json", member("b", "2.0.0")),
    ]
}

#[test]
fn a_deno_pattern_releases_its_packages_without_the_excluded_ones() {
    let files = deno("[\"packages/*\", \"!packages/b\"]");
    let files = files.each_ref().map(|(name, text)| (*name, text.as_str()));
    let changed = ["packages/a/change", "packages/b/change"];
    let repo = repository(&files, "feat: add", &changed);
    let path = repo.path();

    bump(path, &[]);

    let tags = git(path, &["tag", "--points-at", "HEAD"]);
    assert_eq!(tags, "a@1.1.0\nv3.1.0\n");
    let a = versions(path, "packages/a/deno.json");
    assert_eq!(a, ["\"version\": \"1.1.0\""]);
    let b = versions(path, "packages/b/deno.json");
    assert_eq!(b, ["\"version\": \"2.0.0\""]);
}

/// The bump must not release packages that the workspace does not have.
#[test]
fn a_deno_list_without_a_package_stops_the_bump() {
    for list in ["[\"apps/*\"]", "[\".\"]"] {
        let files = deno(list);
        let files = files.each_ref().map(|(name, text)| (*name, text.as_str()));
        let repo = repository(&files, "feat: add", &["packages/a/change"]);
        let path = repo.path();
        let refs = git(path, &["for-each-ref"]);

        for args in [&[][..], &["--dry-run"], &["--stable"]] {
            let output = std::process::Command::new(env!("CARGO_BIN_EXE_git-std"))
                .arg("bump")
                .args(args)
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("GIT_STD_NO_UPDATE_CHECK", "1")
                .current_dir(path)
                .output()
                .unwrap();

            assert_eq!(output.status.code(), Some(2), "{args:?}: {output:?}");
            let error = String::from_utf8_lossy(&output.stderr);
            let cause = "no packages found: the workspace list in deno.json gives no package";
            assert!(error.contains(cause), "{args:?}: {error}");
            assert_eq!(git(path, &["for-each-ref"]), refs, "{args:?}");
            assert_eq!(git(path, &["status", "--porcelain"]), "", "{args:?}");
        }
    }
}
