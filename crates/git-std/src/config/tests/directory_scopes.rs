use super::*;
use crate::config::PackageConfig;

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
