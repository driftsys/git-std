//! The complete content of the manifests in which `git std bump` changes
//! dependencies, and how the bump reports and releases these files.

mod monorepo_support;

use std::path::Path;

use monorepo_support::{
    BOTH, CARGO_A, CARGO_B, bump, bump_output, cargo, git, repository, versions,
};
use serde_json::Value;

/// The configuration, and the version of `b` before and after the bump.
const MODES: [(&str, &str, &str); 2] = [
    ("monorepo = true\n", "2.0.0", "3.0.0"),
    ("", "3.0.0", "4.0.0"),
];

fn released(repo: &Path, file: &str) -> String {
    git(repo, &["show", &format!("HEAD:{file}")])
}

fn json(repo: &Path, args: &[&str]) -> Value {
    let args = [args, &["--format", "json"]].concat();
    serde_json::from_slice(&bump_output(repo, &args).stdout).unwrap()
}

/// The sorted values of `key` in a list of objects.
fn sorted(list: &Value, key: &str) -> Vec<String> {
    let entries = list.as_array().unwrap().iter();
    let mut values: Vec<_> = entries
        .map(|entry| entry[key].as_str().unwrap().to_string())
        .collect();
    values.sort();
    values
}

/// Only the requirements change, and in monorepo mode the version of `tool`.
#[test]
fn all_other_text_of_a_manifest_stays() {
    let tool = r#"# The tool
[package]
name = "tool" # its name
version = "0.1.0"
edition = "2021"
publish = false

[dependencies]
b   =   { path = "../b",version='MAJOR' }   # partial
b2 = { package = "b", path = "../b", version = "~MAJOR.0" }

[dev-dependencies.b]
# a table
version = "=MAJOR.0.0"
path = "../b"

[build-dependencies]
b.path = "../b"
b.version = "^MAJOR.0.0"

[target.'cfg(unix)'.dependencies]
b = { path = "../b", version = "MAJOR.0" }

[target.'cfg(unix)'.dev-dependencies]
b = { path = "../b", version = "MAJOR.0" }

[target.'cfg(unix)'.build-dependencies]
b = { path = "../b", version = "MAJOR.0" }
"#;
    for (config, old, new) in MODES {
        let before = tool.replace("MAJOR", &old[..1]);
        let b = CARGO_B.replace("2.0.0", old);
        let files = cargo(&[
            (".git-std.toml", config),
            ("crates/b/Cargo.toml", &b),
            ("crates/tool/Cargo.toml", &before),
            ("crates/tool/src/lib.rs", ""),
        ]);
        let repo = repository(&files, "feat!: change", &BOTH);

        bump(repo.path(), &[]);

        let version = if config.is_empty() { "0.1.0" } else { "0.1.1" };
        let expected = tool
            .replace("0.1.0", version)
            .replace("'MAJOR'", &format!("\"{new}\""))
            .replace("MAJOR.0.0", new)
            .replace("MAJOR.0", new);
        assert_eq!(released(repo.path(), "crates/tool/Cargo.toml"), expected);
        assert_eq!(git(repo.path(), &["status", "--porcelain"]), "");
    }
}

#[test]
fn the_older_names_of_the_tables_are_read() {
    let a = format!(
        "{CARGO_A}\n[dev_dependencies]\nb = {{ path = \"../b\", version = \"2.0.0\" }}\n\n\
         [build_dependencies]\nb = {{ path = \"../b\", version = \"2.0.0\" }}\n"
    );
    let files = cargo(&[("crates/a/Cargo.toml", &a)]);
    let repo = repository(&files, "feat!: change", &["crates/b/change"]);

    bump(repo.path(), &[]);

    let manifest = released(repo.path(), "crates/a/Cargo.toml");
    assert_eq!(
        manifest.matches("version = \"3.0.0\"").count(),
        2,
        "{manifest}"
    );
}

#[test]
fn the_dependencies_of_the_crate_in_the_root_change() {
    for (config, old, new) in MODES {
        let root = format!(
            "[package]\nname = \"top\"\nversion = \"3.0.0\"\nedition = \"2021\"\n\n\
             [workspace]\nmembers = [\"crates/*\"]\n\n\
             [dependencies]\nb = {{ path = \"crates/b\", version = \"{old}\" }}\n"
        );
        let b = CARGO_B.replace("2.0.0", old);
        let files = cargo(&[
            (".git-std.toml", config),
            ("Cargo.toml", &root),
            ("src/lib.rs", ""),
            ("crates/b/Cargo.toml", &b),
        ]);
        let repo = repository(&files, "feat!: change", &BOTH);

        bump(repo.path(), &[]);

        let entry = format!("b = {{ path = \"crates/b\", version = \"{new}\" }}");
        let expected = ["version = \"4.0.0\"".to_string(), entry];
        assert_eq!(versions(repo.path(), "Cargo.toml"), expected);
    }
}

/// `b` has the version of the root workspace, or of a workspace that it names.
#[test]
fn a_dependency_on_a_crate_with_an_inherited_version_changes() {
    let a =
        format!("{CARGO_A}\n[dev-dependencies]\nb = {{ path = \"../b\", version = \"3.0.0\" }}\n");
    let b = "[package]\nname = \"b\"\nversion.workspace = true\nedition = \"2021\"\n";
    let named = format!("{b}workspace = \"../..\"\n");
    let root = "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"2\"\n\n\
        [workspace.package]\nversion = \"3.0.0\"\n";
    for (config, _, _) in MODES {
        for b in [b, &named] {
            let files = cargo(&[
                (".git-std.toml", config),
                ("Cargo.toml", root),
                ("crates/a/Cargo.toml", &a),
                ("crates/b/Cargo.toml", b),
            ]);
            let repo = repository(&files, "feat!: change", &BOTH);

            bump(repo.path(), &[]);

            let entry = versions(repo.path(), "crates/a/Cargo.toml").pop().unwrap();
            assert_eq!(entry, "b = { path = \"../b\", version = \"4.0.0\" }");
        }
    }
}

/// Two crates of another workspace share a lock file above their directories.
#[test]
fn a_lock_file_above_the_changed_manifests_is_released() {
    let root = "[workspace]\nmembers = [\"crates/*\"]\nexclude = [\"vendor\"]\nresolver = \"2\"\n";
    let vendor = "[workspace]\nmembers = [\"v\", \"w\"]\nresolver = \"2\"\n";
    let a = format!("{CARGO_A}\n[dev-dependencies]\nv = {{ path = \"../../vendor/v\" }}\n");
    for (config, old, new) in MODES {
        let b = CARGO_B.replace("2.0.0", old);
        let member = |name: &str| {
            format!(
                "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
                 [dependencies]\nb = {{ path = \"../../crates/b\", version = \"{old}\" }}\n"
            )
        };
        let (v, w) = (member("v"), member("w"));
        let files = cargo(&[
            (".git-std.toml", config),
            ("Cargo.toml", root),
            ("crates/a/Cargo.toml", &a),
            ("crates/b/Cargo.toml", &b),
            ("vendor/Cargo.toml", vendor),
            ("vendor/Cargo.lock", "version = 4\n"),
            ("vendor/v/Cargo.toml", &v),
            ("vendor/v/src/lib.rs", ""),
            ("vendor/w/Cargo.toml", &w),
            ("vendor/w/src/lib.rs", ""),
        ]);
        let repo = repository(&files, "feat!: change", &BOTH);
        let locks = ["Cargo.lock", "vendor/Cargo.lock"];

        if config.is_empty() {
            let plan = json(repo.path(), &["--dry-run"]);
            let effects = plan["effects"].as_array().unwrap().iter();
            let mut planned: Vec<_> = effects
                .filter(|effect| effect["kind"] == "lock_sync")
                .map(|effect| effect["target"].as_str().unwrap())
                .collect();
            planned.sort_unstable();
            assert_eq!(planned, locks, "{plan}");
        }
        let result = json(repo.path(), &[]);

        let mut synced: Vec<_> = result["synced_locks"].as_array().unwrap().iter().collect();
        synced.sort_by_key(|lock| lock.as_str());
        assert_eq!(synced, locks, "{result}");
        let lock = released(repo.path(), "vendor/Cargo.lock");
        assert!(lock.contains(&format!("version = \"{new}\"")), "{lock}");
        assert_eq!(git(repo.path(), &["status", "--porcelain"]), "");
    }
}

/// `a` gets a new version and a new dependency, `tool` only the dependency.
#[test]
fn each_file_is_reported_once() {
    use sha2::{Digest, Sha256};

    let on_b = "\n[dependencies]\nb = { path = \"../b\", version = \"3.0.0\" }\n";
    let a = format!("{CARGO_A}{on_b}");
    let b = CARGO_B.replace("2.0.0", "3.0.0");
    let tool = format!(
        "[package]\nname = \"tool\"\nversion = \"0.1.0\"\nedition = \"2021\"\npublish = false\n{on_b}"
    );
    let files = cargo(&[
        (".git-std.toml", ""),
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"2\"\n",
        ),
        ("crates/a/Cargo.toml", &a),
        ("crates/b/Cargo.toml", &b),
        ("crates/tool/Cargo.toml", &tool),
        ("crates/tool/src/lib.rs", ""),
    ]);
    let manifests = ["a", "b", "tool"].map(|name| format!("crates/{name}/Cargo.toml"));
    let only_dependencies = |printed: &str| {
        let lines = printed.lines().map(str::trim);
        let lines = lines.filter(|line| line.contains("dependencies updated"));
        lines
            .map(|l| l.split_whitespace().next().unwrap().to_string())
            .collect::<Vec<_>>()
    };

    let repo = repository(&files, "feat!: change", &BOTH);
    let printed = bump(repo.path(), &["--dry-run"]);
    assert_eq!(
        only_dependencies(&printed),
        [manifests[2].clone()],
        "{printed}"
    );
    let plan = json(repo.path(), &["--dry-run"]);
    assert_eq!(sorted(&plan["updated_files"], "path"), manifests);
    let effects = plan["effects"].as_array().unwrap().iter();
    let effects: Vec<_> = effects
        .filter(|e| e["kind"] == "version_file")
        .cloned()
        .collect();
    assert_eq!(sorted(&Value::from(effects.clone()), "target"), manifests);
    let of_tool = effects
        .iter()
        .find(|e| e["target"] == manifests[2].as_str())
        .unwrap();
    assert_eq!(of_tool["fidelity"], "exact", "{of_tool}");
    let digest: String = Sha256::digest(&tool)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let before = of_tool["before_sha256"].as_str().unwrap();
    assert!(before.ends_with(&digest), "{of_tool}");
    let inputs = plan["inputs"]["files"].to_string();
    assert!(inputs.contains(&manifests[2]), "{inputs}");

    let result = json(repo.path(), &[]);
    assert_eq!(sorted(&result["updated_files"], "path"), manifests);
    let updated = result["updated_files"].as_array().unwrap().iter();
    let of_tool = updated
        .clone()
        .find(|f| f["path"] == manifests[2].as_str())
        .unwrap();
    assert_eq!(of_tool["old_version"], "", "{of_tool}");

    let repo = repository(&files, "feat!: change", &BOTH);
    let printed = bump(repo.path(), &[]);
    assert_eq!(
        only_dependencies(&printed),
        [manifests[2].clone()],
        "{printed}"
    );
}

/// With a change only in `b`, the package `a` gets no new version.
#[test]
fn a_monorepo_bump_prints_a_line_only_for_a_manifest_without_a_new_version() {
    let a =
        format!("{CARGO_A}\n[dev-dependencies]\nb = {{ path = \"../b\", version = \"2.0.0\" }}\n");
    let files = cargo(&[("crates/a/Cargo.toml", &a)]);
    let line = "crates/a/Cargo.toml  dependencies updated";
    for (changed, count) in [(&BOTH[..], 0), (&BOTH[1..], 1)] {
        let repo = repository(&files, "feat!: change", changed);
        let printed = bump(repo.path(), &[]);
        assert_eq!(printed.matches(line).count(), count, "{printed}");

        let repo = repository(&files, "feat!: change", changed);
        let output = bump_output(repo.path(), &["--format", "json"]);
        let printed = String::from_utf8(output.stderr).unwrap();
        assert!(!printed.contains(line), "{printed}");
    }
}
