//! `git std bump` on a root manifest with `[package].version` and
//! `[workspace.package].version`.

mod version_file_support;

use std::path::Path;
use version_file_support::*;

const LOCKED_M: &str = "name = \"m\"\nversion = \"1.1.0\"";

fn root_manifest(own: &str, shared: &str) -> String {
    format!(
        "[workspace]\nmembers = [\"m\"]\n\n\
         [package]\nname = \"root\"\nversion = \"{own}\"\nedition = \"2021\"\n\n\
         [workspace.package]\nversion = \"{shared}\"\n"
    )
}

fn generate_lock_file(repo: &Path) {
    let output = std::process::Command::new("cargo")
        .args(["generate-lockfile", "--offline"])
        .current_dir(repo)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
}

/// Bump a workspace whose member inherits the version `shared`.
fn assert_both_get_the_version(own: &str, shared: &str) {
    let manifest = root_manifest(own, shared);
    let member = format!("{INHERITED}edition = \"2021\"\n");
    let version_file = format!("{shared}\n");
    let repo = repository(&[
        (".gitignore", "target\n"),
        ("Cargo.toml", &manifest),
        ("src/lib.rs", ""),
        ("m/Cargo.toml", &member),
        ("m/src/lib.rs", ""),
        ("m/VERSION", &version_file),
    ]);
    let path = repo.path();
    generate_lock_file(path);
    git(path, &["add", "."]);
    git(
        path,
        &["commit", "--quiet", "-m", "chore: add the lock file"],
    );
    let plan = succeeds(path, &["bump", "--dry-run", "--format", "json"]);

    succeeds(path, &["bump"]);

    assert_eq!(
        released(path, "Cargo.toml"),
        root_manifest("1.1.0", "1.1.0")
    );
    assert_exact_hash(path, &plan.stdout, "Cargo.toml");
    assert!(released(path, "Cargo.lock").contains(LOCKED_M));
    assert_eq!(released(path, "m/VERSION"), "1.1.0\n");
    succeeds(path, &["tag", "HEAD", "--dry-run"]);
}

#[test]
fn both_versions_get_the_new_version() {
    assert_both_get_the_version("1.0.0", "1.0.0");
}

#[test]
fn a_shared_version_that_differs_gets_the_new_version() {
    assert_both_get_the_version("1.0.0", "0.3.0");
}

#[test]
fn each_form_of_the_two_versions_keeps_its_comments_and_layout() {
    let package = "[package]\nname = \"root\"\nversion = '1.0.0' # own\n";
    let shared = "[workspace.package]\nversion='1.0.0' # shared\n";
    for manifest in [
        format!("{package}\n{shared}"),
        format!("{package}\n{shared}").replace('\n', "\r\n"),
        format!("[workspace]\npackage = {{ version = \"1.0.0\" }} # shared\n\n{package}"),
        format!("[workspace]\npackage.version = \"1.0.0\" # shared\n\n{package}"),
        format!("[package] # own\nname = \"root\"\nversion = \"1.0.0\"\n\n{shared}"),
        format!("package.name = \"root\"\npackage.version = \"1.0.0\" # own\n\n{shared}"),
    ] {
        let repo = repository(&[("Cargo.toml", &manifest), ("src/lib.rs", "")]);
        let path = repo.path();
        let plan = succeeds(path, &["bump", "--dry-run", "--format", "json"]);

        succeeds(path, &["bump"]);

        let expected = manifest.replace("1.0.0", "1.1.0");
        assert_eq!(released(path, "Cargo.toml"), expected, "{manifest:?}");
        assert_exact_hash(path, &plan.stdout, "Cargo.toml");
    }
}

/// `bump --stable` writes one version into all files, also in a monorepo.
#[test]
fn a_stable_bump_of_a_monorepo_writes_both_versions() {
    let manifest = root_manifest("1.0.0", "1.0.0");
    let config = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"a\"\n";
    let repo = repository(&[
        (".git-std.toml", config),
        ("Cargo.toml", &manifest),
        ("src/lib.rs", ""),
        ("m/Cargo.toml", INHERITED),
        ("m/src/lib.rs", ""),
    ]);
    let path = repo.path();

    succeeds(path, &["bump", "--stable"]);

    assert_eq!(
        released(path, "Cargo.toml"),
        root_manifest("2.0.0", "2.0.0")
    );
}
