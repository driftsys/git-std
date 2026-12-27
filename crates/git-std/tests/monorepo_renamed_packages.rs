//! `git std bump` stops for a discovered package if the tag of its last release has the name
//! of its directory: it would release its old commits again.

mod version_file_support;

use std::path::Path;
use version_file_support::*;

const MONOREPO: &str = "monorepo = true\n";
const LIST: &str = r#"["packages/*"]"#;
const TWO_LISTS: &str = r#"["packages/*", "apps/*", "libs/*"]"#;

fn manifest(name: &str, version: &str) -> String {
    format!("{{\"name\": \"{name}\", \"version\": \"{version}\"}}")
}

/// An npm workspace with a first commit, and `tags` on this commit.
fn npm(config: &str, entries: &str, files: &[(&str, &str)], tags: &[&str]) -> tempfile::TempDir {
    let root = format!("{{\"workspaces\": {entries}}}");
    let mut all = vec![(".git-std.toml", config), ("package.json", &root)];
    all.extend(files);
    let repo = repository(&all);
    for tag in tags {
        git(repo.path(), &["tag", tag, "v1.0.0"]);
    }
    repo
}

/// `@s/web` 1.4.2 in `packages/web` and `@s/api` 2.0.0 in `packages/api`. Then one commit in
/// `packages/web`.
fn workspace(config: &str, entries: &str, tags: &[&str]) -> tempfile::TempDir {
    let web = manifest("@s/web", "1.4.2");
    let api = manifest("@s/api", "2.0.0");
    let files = [
        ("packages/web/package.json", &*web),
        ("packages/api/package.json", &*api),
    ];
    let repo = npm(config, entries, &files, tags);
    commit(repo.path(), "packages/web/new", "fix(web): change");
    repo
}

/// Two directories with the name `web`.
fn two_directories(web: (&str, &str), site: &str, tags: &[&str]) -> tempfile::TempDir {
    let web = manifest(web.0, web.1);
    let site = manifest("@s/site", site);
    let files = [
        ("packages/web/package.json", &*web),
        ("apps/web/package.json", &*site),
    ];
    npm(MONOREPO, TWO_LISTS, &files, tags)
}

fn commit(repo: &Path, file: &str, message: &str) {
    commit_text(repo, file, message, message);
}

fn commit_text(repo: &Path, file: &str, content: &str, message: &str) {
    let file = repo.join(file);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, content).unwrap();
    git(repo, &["add", "."]);
    git(repo, &["commit", "--quiet", "-m", message]);
}

/// The new version and the number of commits of each planned package.
fn planned(repo: &Path) -> Vec<String> {
    let output = succeeds(repo, &["bump", "--dry-run", "--format", "json"]);
    let plan: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let packages = plan["packages"].as_array().unwrap().iter();
    let field = |package: &serde_json::Value, key: &str| package[key].as_str().unwrap().to_string();
    let mut planned: Vec<_> = packages
        .map(|package| {
            let name = field(package, "name");
            let version = field(package, "new_version");
            format!("{name} {version} ({})", package["commit_count"])
        })
        .collect();
    planned.sort();
    planned
}

/// The bump names exactly `packages`, prints a command for each pair of a new and an old tag
/// in `commands`, and changes nothing.
fn assert_stops(repo: &Path, packages: &str, commands: &[(&str, &str)]) {
    let state = || git(repo, &["for-each-ref"]) + &git(repo, &["status", "--porcelain"]);
    let before = state();
    // `--yes`: the bump can be on another branch than `main`.
    let output = std_command(repo, &["bump", "--yes"]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert_eq!(state(), before);
    let error = text(&output.stderr);
    assert!(error.contains(&format!("in it: {packages}. ")), "{error}");
    let commands: Vec<_> = commands
        .iter()
        .map(|(new, old)| {
            let id = git(repo, &["rev-parse", &format!("{old}^{{commit}}")]);
            format!("git tag {new} {}", id.trim())
        })
        .collect();
    assert_eq!(printed_commands(&error), commands, "{error}");
}

fn printed_commands(error: &str) -> Vec<&str> {
    let lines = error.lines().map(str::trim);
    lines.filter(|line| line.starts_with("git tag ")).collect()
}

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
            &["bump", "--release-as", "minor", "--package", "@s/web"],
        ] {
            let output = std_command(path, args);
            assert_eq!(output.status.code(), Some(2), "{args:?}: {output:?}");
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
    let deno = [
        ("deno.json", "{\"workspace\": [\"./libs/web\"]}"),
        (
            "libs/web/deno.json",
            "{\"name\": \"s-web\", \"version\": \"1.4.2\"}",
        ),
    ];
    for files in [cargo, deno] {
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

#[test]
fn a_tag_of_the_other_directory_with_the_same_name_does_not_stop_a_released_package() {
    let tags = ["web@1.4.2", "@s/web@1.4.2", "@s/site@1.0.0"];
    let repo = two_directories(("@s/web", "1.4.2"), "1.4.2", &tags);
    let path = repo.path();
    commit(path, "apps/web/new", "fix(site): change");
    assert_eq!(planned(path), ["@s/site 1.0.1 (1)"]);

    // Also if `web@1.4.2` is not the last release of `@s/web` any more.
    let web = manifest("@s/web", "1.4.3");
    commit_text(path, "packages/web/package.json", &web, "chore: release");
    git(path, &["tag", "@s/web@1.4.3"]);
    assert_eq!(planned(path), ["@s/site 1.0.1 (1)"]);
}

/// The versions of calver do not show which release is the last one.
#[test]
fn a_calver_package_with_a_release_under_its_name_continues_from_it() {
    let tags = ["@s/web@2020.1.0", "@s/api@2020.1.0"];
    let repo = workspace("monorepo = true\nscheme = \"calver\"\n", LIST, &tags);
    let path = repo.path();
    let web = manifest("@s/web", "2020.2.0");
    commit_text(path, "packages/web/package.json", &web, "chore: release");
    git(path, &["tag", "web@2020.2.0"]);
    commit(path, "packages/web/next", "fix(web): next");
    let planned = planned(path);
    assert_eq!(planned.len(), 1, "{planned:?}");
    assert!(planned[0].starts_with("@s/web 20"), "{planned:?}");
    assert!(planned[0].ends_with(" (3)"), "{planned:?}");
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

/// `packages/web` had the releases of `web`, and `apps/web` is another package.
#[test]
fn a_package_in_another_directory_with_the_same_name_is_released() {
    // `packages/web` has a new name and its new tag.
    let released = |site_tags: &[&str]| {
        let tags = [&["web@1.1.0"], site_tags].concat();
        let repo = two_directories(("web", "1.1.0"), "0.1.1", &tags);
        let web = manifest("web", "1.1.1");
        commit_text(
            repo.path(),
            "packages/web/package.json",
            &web,
            "fix(web): x",
        );
        git(repo.path(), &["tag", "web@1.1.1"]);
        repo
    };
    let repo = released(&["@s/site@0.1.1"]);
    let path = repo.path();
    let web = manifest("@s/web", "1.1.1");
    commit_text(
        path,
        "packages/web/package.json",
        &web,
        "chore(web): rename",
    );
    git(path, &["tag", "@s/web@1.1.1", "web@1.1.1"]);
    commit(path, "apps/web/new", "fix(site): change");
    assert_eq!(planned(path), ["@s/site 0.1.2 (1)"]);

    // `packages/web` is deleted, and `apps/web` is new.
    let files = [("packages/web/package.json", &*manifest("web", "1.1.1"))];
    let repo = npm(MONOREPO, TWO_LISTS, &files, &["web@1.1.1"]);
    let path = repo.path();
    git(path, &["rm", "-r", "--quiet", "packages/web"]);
    let site = manifest("@s/site", "0.1.0");
    commit_text(path, "apps/web/package.json", &site, "fix: add the site");
    assert_eq!(planned(path), ["@s/site 0.1.1 (1)"]);

    // `packages/web` has a new name and is now `libs/web`.
    for site_tags in [&["@s/site@0.1.1"][..], &[]] {
        let repo = released(site_tags);
        let path = repo.path();
        std::fs::create_dir(path.join("libs")).unwrap();
        git(path, &["mv", "packages/web", "libs/web"]);
        commit_text(path, "libs/web/package.json", &web, "refactor(web): move");
        commit(path, "libs/web/new", "fix(web): change");
        commit(path, "apps/web/new", "fix(site): change");
        if site_tags.is_empty() {
            assert_stops(path, "'@s/site' (tag 'web@1.1.1')", &[]);
        } else {
            assert_eq!(planned(path), ["@s/site 0.1.2 (1)", "@s/web 1.1.2 (2)"]);
        }
    }
}

/// The version files do not confirm a release with the old name.
#[test]
fn a_package_with_a_release_under_its_name_continues_from_it() {
    for (tags, later, expected) in [
        (&["web@1.1.0"][..], "@s/web@1.2.0", "@s/web 1.2.1 (1)"),
        (&["web@3.0.0"], "@s/web@1.0.0", "@s/web 1.0.1 (1)"),
        (&["@s/web@2.0.0"], "web@1.1.0", "@s/web 2.0.1 (2)"),
        (&["@s/web@1.1.0"], "web@1.1.0", "@s/web 1.1.1 (2)"),
        (&["@s/web@1.0.0"], "web@1.1.0", "@s/web 1.0.1 (2)"),
    ] {
        let tags = [tags, &["@s/api@2.0.0"]].concat();
        let repo = workspace(MONOREPO, LIST, &tags);
        git(repo.path(), &["tag", later]);
        commit(repo.path(), "packages/web/next", "fix(web): next");
        assert_eq!(planned(repo.path()), [expected], "{tags:?} {later}");
    }
}

#[test]
fn a_release_with_the_old_name_on_another_branch_does_not_stop_the_bump() {
    let tags = ["web@1.1.0", "@s/web@1.1.0", "@s/api@2.0.0"];
    let repo = workspace(MONOREPO, LIST, &tags);
    let path = repo.path();
    let major = manifest("@s/web", "2.0.0");
    commit_text(path, "packages/web/package.json", &major, "chore: release");
    git(path, &["tag", "@s/web@2.0.0"]);
    git(
        path,
        &["checkout", "--quiet", "-b", "maintenance", "v1.0.0"],
    );
    let patch = manifest("@s/web", "1.1.1");
    commit_text(path, "packages/web/package.json", &patch, "chore: release");
    git(path, &["tag", "web@1.1.1"]);
    git(path, &["checkout", "--quiet", "main"]);
    commit(path, "packages/web/next", "fix(web): next");
    assert_eq!(planned(path), ["@s/web 2.0.1 (1)"]);

    // The dates of the commits have no effect.
    for (directory_date, own_date) in [("2030-01-02", "2030-01-01"), ("2030-01-01", "2030-01-02")] {
        let repo = workspace(MONOREPO, LIST, &["@s/api@2.0.0"]);
        let path = repo.path();
        let commit_at = |date: &str| {
            let commit = ["commit", "--quiet", "--allow-empty", "-m", "fix: release"];
            let mut command = std::process::Command::new("git");
            let command = command.current_dir(path).args(commit).envs(NO_USER_CONFIG);
            let command = command.env("GIT_COMMITTER_DATE", format!("{date}T00:00:00Z"));
            assert!(command.status().unwrap().success());
        };
        git(
            path,
            &["checkout", "--quiet", "-b", "maintenance", "v1.0.0"],
        );
        commit_at(directory_date);
        git(path, &["tag", "web@1.1.0"]);
        git(path, &["checkout", "--quiet", "main"]);
        commit_at(own_date);
        git(path, &["tag", "@s/web@1.2.0"]);
        commit(path, "packages/web/next", "fix(web): next");
        assert_eq!(planned(path), ["@s/web 1.2.1 (1)"]);
    }
}

#[test]
fn a_tag_of_another_package_or_of_a_listed_package_does_not_stop_the_bump() {
    // `web` is the name of another package.
    let web = manifest("web", "1.4.2");
    let repo = workspace(MONOREPO, r#"["packages/*", "n"]"#, &["web@1.4.2"]);
    commit_text(repo.path(), "n/package.json", &web, "fix: add");
    succeeds(repo.path(), &["bump", "--dry-run"]);

    let listed = "[[packages]]\nname = \"@s/web\"\npath = \"packages/web\"\n";
    let repo = workspace(&format!("{MONOREPO}{listed}"), LIST, &["web@1.4.2"]);
    succeeds(repo.path(), &["bump", "--dry-run"]);

    // The package has the name of its directory.
    let files = [("packages/web/package.json", &*web)];
    let repo = npm(MONOREPO, LIST, &files, &["web@1.4.2"]);
    commit(repo.path(), "packages/web/new", "fix: change");
    assert_eq!(planned(repo.path()), ["web 1.4.3 (1)"]);

    // One version for all packages does not come from their tags.
    let repo = workspace(MONOREPO, LIST, &["web@1.4.2"]);
    succeeds(repo.path(), &["bump", "--stable", "--dry-run"]);

    // The first release of each package.
    let repo = workspace(MONOREPO, LIST, &[]);
    let expected = ["@s/api 2.1.0 (1)", "@s/web 1.5.0 (2)"];
    assert_eq!(planned(repo.path()), expected);
}
