//! Temporary projects for version configuration checks.
use std::fs;

use super::version_plan::{git, repository};

/// Set up the requested history and configuration fault.
pub(super) fn project(scheme: &str, tagged: bool, state: &str) -> tempfile::TempDir {
    let repo = repository(scheme, false, None, "fix: init");
    let dir = repo.path();
    if tagged {
        let tag = if scheme == "calver" {
            "v2024.1.0"
        } else {
            "v1.0.0"
        };
        git(dir, &["tag", tag]);
        if state != "idle" {
            let message = if state == "chore" {
                "chore: one"
            } else {
                "fix: one"
            };
            git(dir, &["commit", "--allow-empty", "-qm", message]);
        }
    }
    let settings = match state {
        "pattern" => "[[version_files]]\npath='VERSION'\nregex='('",
        "deno" => {
            fs::write(dir.join("deno.json"), r#"{"workspace":["./"]}"#).unwrap();
            "monorepo=true"
        }
        "names" => {
            "monorepo=true\n[[packages]]\nname='a'\npath='p/a'\n[[packages]]\nname='a'\npath='q/a'"
        }
        "tags" => {
            "monorepo=true\n[versioning]\ntag_template='v{version}'\n[[packages]]\nname='a'\npath='p/a'\n[[packages]]\nname='b'\npath='q/b'"
        }
        "root_tags" => {
            "monorepo=true\n[versioning]\ntag_template='v{version}'\n[[packages]]\nname='a'\npath='p/a'"
        }
        "prefix_tags" => {
            "monorepo=true\n[versioning]\ntag_template='{name}{version}'\n[[packages]]\nname='v2'\npath='p/a'"
        }
        "manifest" => {
            fs::write(dir.join("Cargo.toml"), "[workspace").unwrap();
            "monorepo=true"
        }
        "json" => {
            fs::write(dir.join("package.json"), r#"{"version":"1.0.0",}"#).unwrap();
            ""
        }
        #[cfg(unix)]
        "link" => {
            fs::write(
                dir.join("source"),
                "[package]\nname='demo'\nversion='1.0.0'",
            )
            .unwrap();
            std::os::unix::fs::symlink("source", dir.join("Cargo.toml")).unwrap();
            ""
        }
        "file" => {
            fs::write(dir.join("Cargo.toml"), "[broken").unwrap();
            ""
        }
        #[cfg(unix)]
        "read" => {
            use std::os::unix::fs::PermissionsExt;
            fs::create_dir_all(dir.join("packages/a")).unwrap();
            let file = dir.join("packages/a/Cargo.toml");
            fs::write(&file, "[package]").unwrap();
            fs::set_permissions(file, fs::Permissions::from_mode(0o000)).unwrap();
            "monorepo=true\n[[packages]]\nname='a'\npath='packages/a'"
        }
        "empty" | "idle" | "chore" => "monorepo=true",
        _ => panic!("unknown state {state}"),
    };
    fs::write(
        dir.join(".git-std.toml"),
        format!("scheme='{scheme}'\n{settings}\n"),
    )
    .unwrap();
    repo
}
