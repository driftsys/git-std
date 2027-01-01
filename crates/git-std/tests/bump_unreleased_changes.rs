#![cfg(unix)]
mod node_tool_support;
mod version_file_support;

use node_tool_support::{WRITE, std_with, std_with_install};
use version_file_support::{git, repository, text};

const MANIFEST: &str = r#"{"version":"1.0.0"}"#;

fn assert_lock_committed(lock: &str, install: &str) {
    let before = "{\"version\":\"1.0.0\",\"packages\":{\"\":{\"version\":\"1.0.0\"}}}\n";
    let repo = repository(&[("package.json", MANIFEST), (lock, before)]);
    git(repo.path(), &["commit", "--amend", "-m", "fix: change"]);
    let action = format!("{WRITE}; sed -i.bak \"s/1\\.0\\.0/$new/g\" {lock}; rm {lock}.bak");
    let (output, _) = std_with_install(repo.path(), &["bump"], &action, install);
    assert!(output.status.success(), "{output:?}");
    let errors = text(&output.stderr);
    assert_eq!(
        errors.contains("package-lock.json sync failed"),
        install == "exit 1"
    );
    assert_eq!(
        git(repo.path(), &["show", &format!("HEAD:{lock}")]),
        before.replace("1.0.0", "1.0.1")
    );
    assert_eq!(git(repo.path(), &["status", "--porcelain"]), "");
    assert!(!errors.contains("not in the release commit"), "{errors}");
}

#[test]
fn shrinkwrap_is_committed() {
    assert_lock_committed("npm-shrinkwrap.json", "true");
}

#[test]
fn failed_sync_lock_is_committed() {
    assert_lock_committed("package-lock.json", "exit 1");
}

#[test]
fn nested_lock_is_committed() {
    assert_lock_committed("web/package-lock.json", "true");
}

#[test]
fn incidental_changes_are_named() {
    for mono in [false, true] {
        for args in [
            &["bump"][..],
            &["bump", "--format", "json"],
            &["bump", "--no-commit"],
        ] {
            let config = if mono {
                "monorepo = true\n[[packages]]\nname = 'a'\npath = 'a'\n"
            } else {
                ""
            };
            let manifest = if mono {
                "a/package.json"
            } else {
                "package.json"
            };
            let file = if mono { "a/gen.txt" } else { "gen.txt" };
            let unicode = if mono {
                "a/gén file.txt"
            } else {
                "gén file.txt"
            };
            let repo = repository(&[
                (".git-std.toml", config),
                (manifest, MANIFEST),
                (file, "old"),
                (unicode, "old"),
            ]);
            let (output, _) = std_with(
                repo.path(),
                args,
                &format!("{WRITE}; echo changed > gen.txt; echo changed > 'gén file.txt'"),
            );
            assert!(output.status.success(), "{output:?}");
            let errors = text(&output.stderr);
            let warnings = errors.matches("not in the release commit").count();
            let expected = if args.contains(&"--no-commit") { 0 } else { 2 };
            assert_eq!(warnings, expected, "{errors}");
            assert_eq!(
                errors.contains(&format!(
                    "warning: {file} changed and is not in the release commit"
                )),
                !args.contains(&"--no-commit"),
                "{errors}"
            );
            assert_eq!(git(repo.path(), &["show", &format!("HEAD:{file}")]), "old");
            assert_eq!(
                errors.contains(&format!(
                    "warning: {unicode} changed and is not in the release commit"
                )),
                !args.contains(&"--no-commit"),
                "{errors}"
            );
            if args.contains(&"json") {
                serde_json::from_slice::<serde_json::Value>(&output.stdout).unwrap();
            }
        }
    }
}

#[test]
fn ignored_untracked_lock_is_excluded() {
    let repo = repository(&[
        ("package.json", MANIFEST),
        (".gitignore", "package-lock.json\n"),
    ]);
    let (output, _) = std_with(
        repo.path(),
        &["bump"],
        &format!("{WRITE}; echo changed > package-lock.json"),
    );
    assert!(output.status.success(), "{output:?}");
    assert!(!git(repo.path(), &["ls-files"]).contains("package-lock.json"));
    assert!(!text(&output.stderr).contains("not in the release commit"));
}

#[test]
fn monorepo_lock_is_committed() {
    let repo = repository(&[
        (
            ".git-std.toml",
            "monorepo = true\n[[packages]]\nname = 'a'\npath = 'a'\n",
        ),
        ("a/package.json", MANIFEST),
        ("a/npm-shrinkwrap.json", "{}"),
    ]);
    let (output, _) = std_with(
        repo.path(),
        &["bump"],
        &format!("{WRITE}; echo changed > npm-shrinkwrap.json"),
    );
    assert!(output.status.success(), "{output:?}");
    assert_eq!(git(repo.path(), &["status", "--porcelain"]), "");
    assert_eq!(
        git(repo.path(), &["show", "HEAD:a/npm-shrinkwrap.json"]),
        "changed\n"
    );
}

#[test]
fn failed_list_of_changes_does_not_stop_the_release() {
    let repo = repository(&[
        ("package.json", MANIFEST),
        (".gitattributes", "gen.txt filter=broken\n"),
        ("gen.txt", "old"),
    ]);
    // Git runs the filter to compare the changed file, and `git diff` fails.
    let action = format!(
        "{WRITE}; git config filter.broken.clean false; \
         git config filter.broken.required true; echo changed > gen.txt"
    );
    let (output, _) = std_with(repo.path(), &["bump"], &action);
    assert!(output.status.success(), "{output:?}");
    assert!(!git(repo.path(), &["show", "HEAD:package.json"]).contains("1.0.0"));
}

#[test]
fn only_tracked_files_with_the_exact_lock_name_are_added() {
    let repo = repository(&[("package.json", MANIFEST), ("old-package-lock.json", "old")]);
    std::fs::create_dir(repo.path().join("web")).unwrap();
    let action = format!(
        "{WRITE}; for f in new.txt web/package-lock.json old-package-lock.json; \
         do echo changed > $f; done"
    );
    let (output, _) = std_with(repo.path(), &["bump"], &action);
    assert!(output.status.success(), "{output:?}");
    let errors = text(&output.stderr);
    assert_eq!(
        errors.matches("not in the release commit").count(),
        1,
        "{errors}"
    );
    assert!(
        errors.contains("warning: old-package-lock.json changed and"),
        "{errors}"
    );
    assert_eq!(
        git(repo.path(), &["show", "HEAD:old-package-lock.json"]),
        "old"
    );
    let tracked = git(repo.path(), &["ls-files"]);
    assert!(
        !tracked.contains("new.txt") && !tracked.contains("web/"),
        "{tracked}"
    );
}

#[test]
fn changes_of_a_commit_hook_are_named_only_after_the_commit() {
    for mono in [false, true] {
        for is_refused in [false, true] {
            let config = "monorepo = true\n[[packages]]\nname = 'a'\npath = 'a'\n";
            let config = if mono { config } else { "" };
            let manifest = if mono {
                "a/package.json"
            } else {
                "package.json"
            };
            let repo = repository(&[
                (".git-std.toml", config),
                (manifest, MANIFEST),
                ("gen.txt", "old"),
            ]);
            let hook = repo.path().join(".git/hooks/pre-commit");
            std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
            let end = if is_refused { "exit 1" } else { "exit 0" };
            std::fs::write(&hook, format!("#!/bin/sh\necho new > gen.txt\n{end}\n")).unwrap();
            let mode = std::os::unix::fs::PermissionsExt::from_mode(0o755);
            std::fs::set_permissions(&hook, mode).unwrap();
            let (output, _) = std_with(repo.path(), &["bump"], WRITE);
            assert_eq!(output.status.success(), !is_refused, "{output:?}");
            let errors = text(&output.stderr);
            let warning = "warning: gen.txt changed and is not in the release commit";
            assert_eq!(errors.contains(warning), !is_refused, "{errors}");
        }
    }
}
