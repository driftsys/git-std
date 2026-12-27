//! `git std bump` stops for a discovered package if the tag of its last release has the name
//! of its directory: it would release its old commits again.

mod renamed_package_support;
mod version_file_support;

use std::path::Path;

use renamed_package_support::*;
use version_file_support::{NO_USER_CONFIG, git, repository, std_command, succeeds, text};

/// Run the commands as they are printed, and give the next plan.
fn planned_after_commands(repo: &Path) -> Vec<String> {
    let output = std_command(repo, &["bump", "--dry-run"]);
    let error = text(&output.stderr);
    let commands = printed_commands(&error);
    assert!(!commands.is_empty(), "{error}");
    for command in commands {
        // A shell on Windows reads such a command in the same way.
        let mut arguments = command.split(' ');
        if cfg!(unix) {
            let mut shell = std::process::Command::new("sh");
            let shell = shell.args(["-c", command]).current_dir(repo);
            assert!(shell.envs(NO_USER_CONFIG).status().unwrap().success());
        } else {
            arguments.next();
            git(repo, &arguments.collect::<Vec<_>>());
        }
    }
    planned(repo)
}

#[test]
fn a_package_with_tags_of_its_directory_stops_the_bump() {
    for entries in [
        LIST,
        r#"{"packages": ["packages/*"]}"#,
        r#"["/packages/*"]"#,
        r#"["packages/{web,api}"]"#,
        r#"["packages/w**"]"#,
    ] {
        let repo = workspace(MONOREPO, entries, &["web@1.4.2", "@s/api@2.0.0"]);
        let path = repo.path();
        let command = ("@s/web@1.4.2", "web@1.4.2");
        assert_stops(path, "'@s/web' (tag 'web@1.4.2')", &[command]);
        for args in [
            &["bump", "--dry-run"][..],
            &["bump", "--package", "@s/web"],
            &["bump", "--package", "@s/api"],
            &["bump", "--package", "web"],
            &["bump", "--release-as", "minor", "--package", "@s/web"],
        ] {
            let output = std_command(path, args);
            assert_eq!(output.status.code(), Some(2), "{args:?}: {output:?}");
            let error = text(&output.stderr);
            let expected = "in it: '@s/web' (tag 'web@1.4.2')";
            assert!(error.contains(expected), "{args:?}: {error}");
        }
        let output = std_command(path, &["bump", "--format", "json"]);
        let document: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let diagnostic = &document["diagnostics"][0];
        assert_eq!(diagnostic["code"], "GITSTD-BUMP-PLAN", "{document}");
        // These commands do not release the package.
        succeeds(path, &["version"]);
        succeeds(path, &["changelog", "--package", "@s/web"]);
        assert_eq!(planned_after_commands(path), ["@s/web 1.4.3 (1)"]);
    }
}

#[test]
fn packages_of_cargo_and_deno_stop_the_bump() {
    let cargo = [
        ("Cargo.toml", "[workspace]\nmembers = [\"libs/web\"]\n"),
        (
            "libs/web/Cargo.toml",
            "[package]\nname = \"s-web\"\nversion = \"1.4.2\"\n",
        ),
    ];
    let entries = [
        "./libs/web",
        "libs/web/",
        "./libs/web/",
        "libs/web/.",
        "libs/web//",
        "libs//web",
    ];
    let lists = entries.map(|entry| format!("{{\"workspace\": [\"{entry}\"]}}"));
    let web = manifest("s-web", "1.4.2");
    let deno = lists
        .iter()
        .map(|list| [("deno.json", &**list), ("libs/web/deno.json", &*web)]);
    for files in [cargo].into_iter().chain(deno) {
        let repo = repository(&[&files[..], &[(".git-std.toml", MONOREPO)]].concat());
        let path = repo.path();
        git(path, &["tag", "web@1.4.2", "v1.0.0"]);
        commit(path, "libs/web/new", "fix: change");
        let command = ("s-web@1.4.2", "web@1.4.2");
        assert_stops(path, "'s-web' (tag 'web@1.4.2')", &[command]);
        assert_eq!(planned_after_commands(path), ["s-web 1.4.3 (1)"]);
    }
}

#[test]
fn all_packages_with_tags_of_their_directories_are_named() {
    let repo = workspace(MONOREPO, LIST, &["web@1.4.2", "api@2.0.0"]);
    let packages = "'@s/api' (tag 'api@2.0.0'), '@s/web' (tag 'web@1.4.2')";
    let commands = [("@s/api@2.0.0", "api@2.0.0"), ("@s/web@1.4.2", "web@1.4.2")];
    assert_stops(repo.path(), packages, &commands);
    assert_eq!(planned_after_commands(repo.path()), ["@s/web 1.4.3 (1)"]);
}

/// There is a command only if the version files have the version of the tag.
#[test]
fn the_tags_follow_the_scheme_and_the_template() {
    let template = "[versioning]\ntag_template = \"{name}/v{version}\"\n";
    for (config, tag, api, has_command) in [
        (
            "scheme = \"calver\"\n",
            "web@2020.1.0",
            "@s/api@2020.1.0",
            false,
        ),
        ("scheme = \"patch\"\n", "web@1.4.2", "@s/api@2.0.0", true),
        (template, "web/v1.4.2", "@s/api/v2.0.0", true),
        ("", "web@1.5.0-rc.1", "@s/api@2.0.0", false),
    ] {
        let repo = workspace(&format!("{MONOREPO}{config}"), LIST, &[tag, api]);
        let packages = format!("'@s/web' (tag '{tag}')");
        let own = format!("@s/{tag}");
        let commands = [(&*own, tag)];
        let commands = if has_command { &commands[..] } else { &[] };
        assert_stops(repo.path(), &packages, commands);
        if has_command {
            assert_eq!(planned_after_commands(repo.path()), ["@s/web 1.4.3 (1)"]);
        } else {
            git(repo.path(), &["tag", &own, "v1.0.0"]);
            succeeds(repo.path(), &["bump", "--dry-run"]);
        }
    }
}

/// One release commit had the tags of all packages.
#[test]
fn a_tag_of_another_package_on_the_same_commit_does_not_count() {
    let web = "'@s/web' (tag 'web@1.4.2')";
    let command = ("@s/web@1.4.2", "web@1.4.2");
    let tags = ["web@1.4.2", "api@2.0.0", "@s/api@2.0.0"];
    let repo = workspace(MONOREPO, LIST, &tags);
    assert_stops(repo.path(), web, &[command]);
    assert_eq!(planned_after_commands(repo.path()), ["@s/web 1.4.3 (1)"]);

    let files = [
        ("packages/web/package.json", &*manifest("@s/web", "1.4.2")),
        ("packages/api/package.json", &*manifest("api", "2.0.0")),
    ];
    let repo = npm(MONOREPO, LIST, &files, &tags[..2]);
    commit(repo.path(), "packages/web/new", "fix(web): change");
    assert_stops(repo.path(), web, &[command]);
    assert_eq!(planned_after_commands(repo.path()), ["@s/web 1.4.3 (1)"]);

    // The other package has the same version.
    let files = [
        ("packages/web/package.json", &*manifest("@s/web", "1.4.2")),
        ("packages/api/package.json", &*manifest("@s/api", "1.4.2")),
    ];
    let repo = npm(MONOREPO, LIST, &files, &["web@1.4.2", "@s/api@1.4.2"]);
    commit(repo.path(), "packages/web/new", "fix(web): change");
    assert_stops(repo.path(), web, &[command]);
    assert_eq!(planned_after_commands(repo.path()), ["@s/web 1.4.3 (1)"]);
}

/// An older version of git-std released the package once more under the old name.
#[test]
fn a_later_release_with_the_old_name_stops_the_bump() {
    let tags = ["web@1.4.2", "@s/web@1.4.2", "@s/api@2.0.0"];
    for is_maintenance in [false, true] {
        let repo = workspace(MONOREPO, LIST, &tags);
        let path = repo.path();
        if is_maintenance {
            let major = manifest("@s/web", "2.0.0");
            commit_text(path, "packages/web/package.json", &major, "chore: release");
            git(path, &["tag", "@s/web@2.0.0"]);
            git(
                path,
                &["checkout", "--quiet", "-b", "maintenance", "HEAD~1"],
            );
        }
        let patch = manifest("@s/web", "1.4.3");
        commit_text(path, "packages/web/package.json", &patch, "chore: release");
        git(path, &["tag", "web@1.4.3"]);
        // A release of another package, with the same version.
        git(path, &["tag", "@s/api@1.4.3"]);
        commit(path, "packages/web/next", "fix(web): next");
        let command = ("@s/web@1.4.3", "web@1.4.3");
        assert_stops(path, "'@s/web' (tag 'web@1.4.3')", &[command]);
        assert_eq!(planned_after_commands(path), ["@s/web 1.4.4 (1)"]);
    }
}

#[test]
fn a_command_needs_the_version_of_the_tag_in_the_files() {
    let files = [("packages/web/package.json", "{\"name\": \"@s/web\"}")];
    let repo = npm(MONOREPO, LIST, &files, &["web@1.4.2"]);
    assert_stops(repo.path(), "'@s/web' (tag 'web@1.4.2')", &[]);

    let repo = workspace(MONOREPO, LIST, &["web@1.3.0"]);
    assert_stops(repo.path(), "'@s/web' (tag 'web@1.3.0')", &[]);

    // The new tag is there, but it is not a release.
    let repo = workspace(MONOREPO, LIST, &["web@1.4.2"]);
    git(repo.path(), &["tag", "@s/web@1.4.2", "v1.0.0^{tree}"]);
    assert_stops(repo.path(), "'@s/web' (tag 'web@1.4.2')", &[]);
}

#[test]
fn of_two_directories_with_one_name_the_files_show_the_released_one() {
    let site = "'@s/site' (tag 'web@1.4.2')";
    let both = format!("{site}, '@s/web' (tag 'web@1.4.2')");
    let web = ("@s/web", "1.4.2");
    let repo = two_directories(web, "0.1.0", &["web@1.4.2"]);
    assert_stops(repo.path(), &both, &[("@s/web@1.4.2", "web@1.4.2")]);
    // Nothing shows that `@s/site` has no release.
    git(repo.path(), &["tag", "@s/web@1.4.2", "web@1.4.2"]);
    assert_stops(repo.path(), site, &[]);

    let repo = two_directories(web, "1.4.2", &["web@1.4.2"]);
    assert_stops(repo.path(), &both, &[]);
}

/// `@s/site` has the version of `@s/web` in its files, but the tag is a release of `@s/web`.
#[test]
fn a_tag_of_the_other_directory_with_the_same_name_is_not_confirmed() {
    let web = ("@s/web", "1.4.2");
    let tags = ["web@1.4.2", "@s/web@1.4.2"];
    let repo = two_directories(web, "1.4.2", &tags);
    assert_stops(repo.path(), "'@s/site' (tag 'web@1.4.2')", &[]);
}

/// After a squash merge, the commit of the release is not in the history. The lower version of
/// `@s/site` does not hide the release of `@s/web`.
#[test]
fn a_release_outside_the_history_of_one_of_two_directories_stops_the_bump() {
    let command = ("@s/web@1.4.2", "web@1.4.2");
    // For `@s/site`, an older tag in the history would count without its own tag.
    for tags in [&[][..], &["web@1.0.0", "@s/site@0.1.0"]] {
        let repo = two_directories(("@s/web", "1.4.2"), "0.1.0", tags);
        let path = repo.path();
        git(path, &["checkout", "--quiet", "-b", "release"]);
        commit(path, "packages/web/released", "feat(web)!: release");
        git(path, &["tag", "web@1.4.2"]);
        git(path, &["checkout", "--quiet", "main"]);
        commit(path, "packages/web/new", "fix(web): change");
        assert_stops(path, "'@s/web' (tag 'web@1.4.2')", &[command]);
        let planned = planned_after_commands(path);
        assert!(planned.contains(&"@s/web 1.4.3 (1)".to_string()));
        assert_eq!(planned.len(), if tags.is_empty() { 2 } else { 1 });
    }
}

/// `web@2.0.0` on another branch is higher than the version of `@s/web`, but not higher than
/// the one of `@s/site`, which has a directory with the same name.
fn assert_stops_with_a_higher_tag_on_another_branch(own: &[&str], has_directory: bool) {
    let tags = [&["web@1.4.2", "@s/site@5.0.0"], own].concat();
    let repo = two_directories(("@s/web", "1.4.2"), "5.0.0", &tags);
    let path = repo.path();
    git(path, &["checkout", "--quiet", "-b", "next"]);
    if !has_directory {
        git(path, &["rm", "-r", "--quiet", "packages/web"]);
    }
    commit(path, "next", "chore: next");
    git(path, &["tag", "web@2.0.0"]);
    git(path, &["checkout", "--quiet", "main"]);
    commit(path, "packages/web/new", "fix(web): change");
    let command = ("@s/web@1.4.2", "web@1.4.2");
    assert_stops(path, "'@s/web' (tag 'web@1.4.2')", &[command]);
    assert_eq!(planned_after_commands(path), ["@s/web 1.4.3 (1)"]);
}

#[test]
fn a_higher_tag_on_another_branch_does_not_count_for_the_lower_package() {
    assert_stops_with_a_higher_tag_on_another_branch(&[], true);
}

#[test]
fn a_higher_tag_on_another_branch_does_not_hide_the_release_of_a_package_with_own_tags() {
    assert_stops_with_a_higher_tag_on_another_branch(&["@s/web@1.0.0"], true);
}

#[test]
fn a_higher_tag_on_a_branch_without_the_directory_does_not_hide_the_release() {
    assert_stops_with_a_higher_tag_on_another_branch(&[], false);
}

/// The tag of `core-2` starts with the prefix of the directory `core` too.
#[test]
fn a_calver_tag_belongs_to_the_directory_with_the_longer_name() {
    let config = "monorepo = true\nscheme = \"calver\"\n[versioning]\n\
                  tag_template = \"{name}-{version}\"\n";
    let core = manifest("@s/core", "1.0.0");
    let core_2 = manifest("@s/core-2", "1.0.0");
    let files = [
        ("packages/core/package.json", &*core),
        ("packages/core-2/package.json", &*core_2),
    ];
    let repo = npm(config, LIST, &files, &["core-2-2020.1.0"]);
    assert_stops(repo.path(), "'@s/core-2' (tag 'core-2-2020.1.0')", &[]);
}

/// The prefix of the root tags is `v`.
#[test]
fn a_directory_whose_name_starts_with_the_prefix_of_the_root_stops_the_bump() {
    let files = [(
        "packages/vscode/package.json",
        &*manifest("@s/vscode", "1.0.0"),
    )];
    let repo = npm(MONOREPO, LIST, &files, &["vscode@1.0.0"]);
    let command = ("@s/vscode@1.0.0", "vscode@1.0.0");
    assert_stops(repo.path(), "'@s/vscode' (tag 'vscode@1.0.0')", &[command]);
}

#[test]
fn the_command_has_no_character_that_a_shell_reads() {
    let web = manifest("@s/web", "1.4.2");
    let files = [("packages/it's/package.json", &*web)];
    let repo = npm(MONOREPO, LIST, &files, &["it's@1.4.2"]);
    commit(repo.path(), "packages/it's/new", "fix(web): change");
    let command = ("@s/web@1.4.2", "it's@1.4.2");
    assert_stops(repo.path(), "'@s/web' (tag 'it's@1.4.2')", &[command]);
    assert_eq!(planned_after_commands(repo.path()), ["@s/web 1.4.3 (1)"]);

    let web = manifest("we'b", "1.4.2");
    let files = [("packages/web/package.json", &*web)];
    let repo = npm(MONOREPO, LIST, &files, &["web@1.4.2"]);
    assert_stops(repo.path(), "'we'b' (tag 'web@1.4.2')", &[]);
}
