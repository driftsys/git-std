use super::*;
use crate::config::PackageConfig;

#[test]
fn discover_scopes_from_crates() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("crates/auth")).unwrap();
    std::fs::create_dir_all(dir.path().join("crates/api")).unwrap();
    let scopes = discover_scopes(dir.path());
    assert_eq!(scopes, vec!["api", "auth"]);
}

#[test]
fn discover_scopes_from_packages_and_modules() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("packages/ui")).unwrap();
    std::fs::create_dir_all(dir.path().join("modules/core")).unwrap();
    let scopes = discover_scopes(dir.path());
    assert_eq!(scopes, vec!["core", "ui"]);
}

#[test]
fn discover_scopes_deduplicates() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("crates/shared")).unwrap();
    std::fs::create_dir_all(dir.path().join("packages/shared")).unwrap();
    let scopes = discover_scopes(dir.path());
    assert_eq!(scopes, vec!["shared"]);
}

#[test]
fn discover_scopes_ignores_files() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("crates/auth")).unwrap();
    std::fs::write(dir.path().join("crates/README.md"), "hi").unwrap();
    let scopes = discover_scopes(dir.path());
    assert_eq!(scopes, vec!["auth"]);
}

#[test]
fn discover_scopes_empty_when_no_matching_dirs() {
    let dir = tempfile::tempdir().unwrap();
    let scopes = discover_scopes(dir.path());
    assert!(scopes.is_empty());
}

#[test]
fn discover_scopes_non_standard_names() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("crates/my-crate_v2")).unwrap();
    std::fs::create_dir_all(dir.path().join("crates/123")).unwrap();
    let scopes = discover_scopes(dir.path());
    assert_eq!(scopes, vec!["123", "my-crate_v2"]);
}

#[test]
fn to_lint_config_auto_discovers_scopes() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("crates/auth")).unwrap();
    std::fs::create_dir_all(dir.path().join("crates/api")).unwrap();
    let config = ProjectConfig {
        types: vec!["feat".into()],
        scopes: ScopesConfig::Auto,
        ..Default::default()
    };
    let lint = config.to_lint_config(true, dir.path());
    // No `origin` remote in this temp dir, so the meta-scope falls back to
    // the default "root".
    assert_eq!(
        lint.scopes,
        Some(vec![
            "api".into(),
            "auth".into(),
            "root".into(),
            "release".into()
        ])
    );
    assert!(lint.require_scope);
}

#[test]
fn to_lint_config_auto_empty_workspace() {
    let dir = tempfile::tempdir().unwrap();
    let config = ProjectConfig {
        types: vec!["feat".into()],
        scopes: ScopesConfig::Auto,
        ..Default::default()
    };
    let lint = config.to_lint_config(true, dir.path());
    assert!(lint.scopes.is_none());
    assert!(!lint.require_scope);
}

#[test]
fn resolved_scopes_auto() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("packages/web")).unwrap();
    let config = ProjectConfig {
        scopes: ScopesConfig::Auto,
        ..Default::default()
    };
    // No `origin` remote in this temp dir, so the meta-scope falls back to
    // the default "root".
    assert_eq!(
        config.resolved_scopes(dir.path(), None),
        vec!["root", "web"]
    );
}

#[test]
fn resolved_scopes_list() {
    let dir = tempfile::tempdir().unwrap();
    let config = ProjectConfig {
        scopes: ScopesConfig::List(vec!["auth".into()]),
        ..Default::default()
    };
    assert_eq!(config.resolved_scopes(dir.path(), None), vec!["auth"]);
}

#[test]
fn resolved_scopes_none() {
    let dir = tempfile::tempdir().unwrap();
    let config = ProjectConfig {
        scopes: ScopesConfig::None,
        ..Default::default()
    };
    assert!(config.resolved_scopes(dir.path(), None).is_empty());
}

/// Initialize a bare git repo with an `origin` remote for meta-scope tests.
fn init_repo_with_remote(dir: &std::path::Path, remote_url: &str) {
    let run = |args: &[&str]| {
        let output = std::process::Command::new("git")
            .current_dir(dir)
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr)
        );
    };
    run(&["init"]);
    run(&["remote", "add", "origin", remote_url]);
}

#[test]
fn resolved_scopes_auto_meta_scope_from_remote() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("crates/api")).unwrap();
    init_repo_with_remote(dir.path(), "git@github.com:driftsys/git-std.git");
    let config = ProjectConfig {
        scopes: ScopesConfig::Auto,
        ..Default::default()
    };
    assert_eq!(
        config.resolved_scopes(dir.path(), None),
        vec!["api", "git-std"]
    );
}

#[test]
fn resolved_scopes_auto_meta_scope_custom_default() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("crates/api")).unwrap();
    let config = ProjectConfig {
        scopes: ScopesConfig::Auto,
        default_scope: "meta".into(),
        ..Default::default()
    };
    // No `origin` remote, so the custom `default_scope` is used.
    assert_eq!(
        config.resolved_scopes(dir.path(), None),
        vec!["api", "meta"]
    );
}

#[test]
fn resolved_scopes_auto_no_meta_scope_when_nothing_discovered() {
    let dir = tempfile::tempdir().unwrap();
    let config = ProjectConfig {
        scopes: ScopesConfig::Auto,
        ..Default::default()
    };
    assert!(config.resolved_scopes(dir.path(), None).is_empty());
}

#[test]
fn resolved_scopes_list_never_gets_meta_scope() {
    let dir = tempfile::tempdir().unwrap();
    init_repo_with_remote(dir.path(), "git@github.com:driftsys/git-std.git");
    let config = ProjectConfig {
        scopes: ScopesConfig::List(vec!["auth".into()]),
        ..Default::default()
    };
    // Explicit lists are already curated — no implicit meta-scope injection.
    assert_eq!(config.resolved_scopes(dir.path(), None), vec!["auth"]);
}

#[test]
fn meta_scope_prefers_remote_over_default_scope() {
    let dir = tempfile::tempdir().unwrap();
    init_repo_with_remote(dir.path(), "https://github.com/driftsys/git-std");
    let config = ProjectConfig {
        default_scope: "meta".into(),
        ..Default::default()
    };
    assert_eq!(config.meta_scope(dir.path()), "git-std");
}

#[test]
fn meta_scope_falls_back_to_default_scope_without_remote() {
    let dir = tempfile::tempdir().unwrap();
    let config = ProjectConfig {
        default_scope: "meta".into(),
        ..Default::default()
    };
    assert_eq!(config.meta_scope(dir.path()), "meta");
}

#[test]
fn default_scope_defaults_to_root() {
    let config = ProjectConfig::default();
    assert_eq!(config.default_scope, "root");
}

#[test]
fn default_scope_parsed_from_config() {
    let config = parse_config("default_scope = \"meta\"\n");
    assert_eq!(config.default_scope, "meta");
}

fn scope_project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (path, content) in files {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
    dir
}

#[test]
fn discovered_directory_and_package_scopes() {
    let dir = scope_project(&[
        ("package.json", r#"{"workspaces":{"packages":["libs/*"]}}"#),
        ("libs/web/package.json", r#"{"name":"@s/web"}"#),
    ]);
    let config = ProjectConfig {
        monorepo: true,
        ..Default::default()
    };
    let found = config.resolved_scopes(dir.path(), None);
    assert!(found.contains(&"web".into()), "{found:?}");
    assert!(found.contains(&"@s/web".into()), "{found:?}");
}

#[test]
fn explicit_list_includes_discovered_directory() {
    let dir = scope_project(&[
        (
            "package.json",
            r#"{"workspaces":{"packages":["packages/*"]}}"#,
        ),
        ("packages/web/package.json", r#"{"name":"@s/web"}"#),
    ]);
    let config = ProjectConfig {
        monorepo: true,
        scopes: ScopesConfig::List(vec!["ci".into()]),
        ..Default::default()
    };
    let found = config.resolved_scopes(dir.path(), None);
    assert!(found.contains(&"web".into()), "{found:?}");
    assert!(found.contains(&"ci".into()), "{found:?}");
}

#[test]
fn excluded_directory_scope() {
    let dir = scope_project(&[
        ("package.json", r#"{"workspaces":["libs/*","!libs/old"]}"#),
        ("libs/a/package.json", "{}"),
        ("libs/old/package.json", "{}"),
    ]);
    let config = ProjectConfig {
        monorepo: true,
        ..Default::default()
    };
    let found = config.resolved_scopes(dir.path(), None);
    assert!(found.contains(&"old".into()), "{found:?}");
}

#[test]
fn unlisted_version_file_scope() {
    let dir = scope_project(&[
        ("deno.json", "{// comment\n\"workspace\":[\"libs/web\"]}"),
        ("libs/web/deno.json", r#"{"name":"@s/web"}"#),
        ("libs/tool/VERSION", "1.0.0"),
        ("libs/notes/README.md", ""),
    ]);
    let config = ProjectConfig {
        monorepo: true,
        ..Default::default()
    };
    let found = config.resolved_scopes(dir.path(), None);
    assert!(found.contains(&"tool".into()), "{found:?}");
    assert!(!found.contains(&"notes".into()), "{found:?}");
}

#[test]
fn explicit_package_excludes_directory_scope() {
    let dir = scope_project(&[("libs/web/package.json", r#"{"name":"@s/web"}"#)]);
    let config = ProjectConfig {
        monorepo: true,
        packages: vec![PackageConfig {
            name: "@s/web".into(),
            path: "libs/web".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    assert!(
        !config
            .resolved_scopes(dir.path(), None)
            .contains(&"web".into())
    );
}

#[test]
fn auto_scope_excludes_libs_without_monorepo() {
    let dir = scope_project(&[("libs/web/package.json", r#"{"name":"@s/web"}"#)]);
    let config = ProjectConfig {
        scopes: ScopesConfig::Auto,
        ..Default::default()
    };
    assert!(
        !config
            .resolved_scopes(dir.path(), None)
            .contains(&"web".into())
    );
}
