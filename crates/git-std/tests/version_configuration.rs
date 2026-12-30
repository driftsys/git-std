//! Configuration checks shared by version queries and the bump.
#[path = "version_plan/calver.rs"]
mod calver;
#[path = "version_configuration/project.rs"]
mod project;
mod version_plan;

use project::project;
use std::path::Path;
use version_plan::{PLAN, command, git, json, repository, stdout};

const EMPTY: &str = "monorepo = true but no packages found (configure [[packages]] or use a supported workspace layout)";
const DUPLICATE: &str =
    "two packages have the name 'a': p/a and q/a (give each package its own name)";
const PATTERN: &str = ".git-std.toml must be corrected";
#[cfg(unix)]
const READ: &str = "cannot read packages/a/Cargo.toml:";

#[track_caller]
fn same_stop(dir: &Path, expected: &str) -> String {
    let mut stderr = None;
    for args in [&["--label"][..], &["--next"], &["--next", "--label"]] {
        let result = command(dir)
            .arg("version")
            .args(args)
            .assert()
            .code(1)
            .stdout("");
        let error = String::from_utf8(result.get_output().stderr.clone()).unwrap();
        assert!(error.contains(expected), "{error}");
        assert_eq!(stderr.get_or_insert(error.clone()), &error);
    }
    stderr.unwrap()
}

#[track_caller]
fn agrees(dir: &Path, expected: &str) -> String {
    let error = same_stop(dir, expected);
    command(dir)
        .args(["bump", "--dry-run"])
        .assert()
        .code(2)
        .stderr(predicates::str::contains(error.clone()));
    error.strip_prefix("error: ").unwrap().trim_end().to_owned()
}

fn warning(dir: &Path, code: &str, message: &str) {
    let doc = json(dir, &["version", "--format", "json"]);
    for key in ["next", "label"] {
        assert_eq!(doc.get(key), Some(&serde_json::Value::Null));
    }
    assert_eq!(
        doc["diagnostics"],
        serde_json::json!([{"code":code,"severity":"warning","message":message}])
    );
}

#[test]
fn empty_before_first_tag() {
    assert_eq!(
        agrees(project("semver", false, "empty").path(), EMPTY),
        EMPTY
    );
}

#[test]
fn empty_after_tag() {
    let repo = project("semver", true, "empty");
    let dir = repo.path();
    assert_eq!(stdout(dir, &["version"]), "1.0.0\n");
    assert_eq!(agrees(dir, EMPTY), EMPTY);
    warning(dir, "GITSTD-BUMP-PLAN", EMPTY);
}

#[test]
fn empty_without_release() {
    for state in ["idle", "chore"] {
        agrees(project("semver", true, state).path(), EMPTY);
    }
}

#[test]
fn empty_deno_list() {
    agrees(
        project("semver", true, "deno").path(),
        "the workspace list in deno.json gives no package",
    );
}

#[test]
fn duplicate_names() {
    for tagged in [false, true] {
        assert_eq!(
            agrees(project("semver", tagged, "names").path(), DUPLICATE),
            DUPLICATE
        );
    }
}

#[cfg(unix)]
#[test]
fn unreadable_manifest_before_duplicate_names() {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    let repo = project("semver", true, "names");
    let package = repo.path().join("p/a");
    fs::create_dir_all(&package).unwrap();
    let manifest = package.join("Cargo.toml");
    fs::write(&manifest, "[package]").unwrap();
    fs::set_permissions(manifest, fs::Permissions::from_mode(0o000)).unwrap();

    for (args, code) in [(["version", "--next"], 1), (["bump", "--dry-run"], 2)] {
        let result = command(repo.path()).args(args).assert().code(code);
        let error = String::from_utf8_lossy(&result.get_output().stderr);
        assert!(
            error.starts_with("error: cannot read p/a/Cargo.toml:"),
            "{error}"
        );
        assert!(!error.contains("two packages have the name"), "{error}");
    }
}

#[test]
fn shared_tags() {
    agrees(
        project("semver", true, "tags").path(),
        "would have the same tags",
    );
}

#[test]
fn invalid_pattern() {
    let repo = project("calver", true, "pattern");
    let dir = repo.path();
    assert_eq!(stdout(dir, &["version"]), "2024.1.0\n");
    let message = agrees(dir, PATTERN);
    warning(dir, "GITSTD-IO-READ", &message);
    let repo = project("semver", true, "pattern");
    agrees(repo.path(), PATTERN);
    command(repo.path())
        .arg("version")
        .assert()
        .code(1)
        .stderr(predicates::str::contains(PATTERN));
    command(repo.path())
        .args(["version", "--format", "json"])
        .assert()
        .code(2)
        .stdout(predicates::str::contains("GITSTD-IO-READ"));
}

#[test]
fn breaking_patch() {
    for (tagged, mono) in [(true, false), (false, false), (true, true)] {
        let repo = repository("patch", mono, Some("1.0.0"), "chore: init");
        let dir = repo.path();
        if tagged {
            git(dir, &["tag", "v1.0.0"]);
        }
        git(dir, &["commit", "--allow-empty", "-qm", "feat!: change"]);
        assert_eq!(
            stdout(dir, &["version", "--next", "--label"]),
            "1.0.1\npatch\n"
        );
    }
}

#[test]
fn bump_agreement() {
    let repo = project("semver", true, "empty");
    let message = agrees(repo.path(), EMPTY);
    command(repo.path())
        .args(PLAN)
        .assert()
        .code(2)
        .stdout(predicates::str::contains(message));
}

#[test]
fn valid_monorepo() {
    let repo = repository("semver", true, None, "fix: one");
    assert_eq!(
        stdout(repo.path(), &["version", "--next", "--label"]),
        "0.0.1\npatch\n"
    );
}

#[cfg(unix)]
#[test]
fn calver_unreadable_package() {
    assert!(agrees(project("calver", false, "read").path(), READ).starts_with(READ));
}

#[test]
fn calver_configuration_without_tag() {
    for (state, message) in [("pattern", PATTERN), ("empty", EMPTY), ("names", DUPLICATE)] {
        agrees(project("calver", false, state).path(), message);
    }
}

#[test]
fn equal_flags() {
    for scheme in ["calver", "semver", "patch"] {
        for tagged in [false, true] {
            for (state, message) in [
                ("file", "cannot write Cargo.toml"),
                ("manifest", "cannot read Cargo.toml"),
                ("json", "cannot write package.json"),
                #[cfg(unix)]
                ("link", "symbolic link"),
                ("pattern", PATTERN),
                ("empty", EMPTY),
                ("deno", "workspace list in deno.json"),
                ("names", DUPLICATE),
                ("tags", "would have the same tags"),
                #[cfg(unix)]
                ("read", READ),
            ] {
                same_stop(project(scheme, tagged, state).path(), message);
            }
            if scheme == "calver" {
                if tagged {
                    same_stop(calver::collision().path(), "tag 'v2' already exists");
                }
                continue;
            }
            let repo = repository(scheme, false, Some("1.0.0"), "fix: init");
            let dir = repo.path();
            if tagged {
                git(dir, &["tag", "v1.0.0"]);
                git(dir, &["commit", "--allow-empty", "-qm", "fix: main"]);
            }
            let next = stdout(dir, &["version", "--next"]);
            git(dir, &["checkout", "-qb", "other"]);
            git(dir, &["commit", "--allow-empty", "-qm", "fix: other"]);
            git(dir, &["tag", &format!("v{}", next.trim())]);
            git(dir, &["checkout", "-q", "main"]);
            same_stop(dir, "already exists");
        }
    }
}

#[cfg(unix)]
#[test]
fn semver_unreadable_package() {
    agrees(project("semver", false, "read").path(), READ);
}

#[test]
fn bare_tag() {
    let repo = repository("semver", false, None, "chore: init");
    let dir = repo.path();
    git(dir, &["tag", "v1.0.0"]);
    git(dir, &["checkout", "-qb", "other"]);
    git(dir, &["commit", "--allow-empty", "-qm", "fix: other"]);
    git(dir, &["tag", "v1.0.1"]);
    git(dir, &["checkout", "-q", "main"]);
    git(dir, &["commit", "--allow-empty", "-qm", "fix: main"]);
    let bare = tempfile::tempdir().unwrap();
    git(
        dir,
        &["clone", "--bare", ".", bare.path().to_str().unwrap()],
    );
    same_stop(bare.path(), "tag 'v1.0.1' already exists");
    git(bare.path(), &["tag", "-d", "v1.0.1"]);
    assert_eq!(stdout(bare.path(), &["version", "--next"]), "1.0.1\n");
}

#[test]
fn ambiguous_root_tags() {
    for (state, message) in [
        (
            "root_tags",
            "the package 'a' (p/a) and the root would have the same tags",
        ),
        (
            "prefix_tags",
            "the tags of the package 'v2' (p/a) would also count as releases of the root",
        ),
    ] {
        same_stop(project("semver", true, state).path(), message);
    }
}
