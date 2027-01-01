#![cfg(unix)]
mod node_tool_support;
mod version_file_support;

use node_tool_support::{WRITE, std_with, std_with_install};
use version_file_support::{git, repository, text};

const A: &str = "{\"version\":\"1.0.0\"}\n";
const B: &str = "{\"version\":\"2.0.0\"}\n";
const CONFIG: &str =
    "monorepo = true\n[[packages]]\nname = 'a'\npath = 'a'\n[[packages]]\nname = 'b'\npath = 'b'\n";
const CROSS_WRITE: &str = "echo \"{\\\"version\\\":\\\"$new\\\"}\" > ../a/package.json";

fn workspace(release_a: bool, extra_config: &str, extra: &[(&str, &str)]) -> tempfile::TempDir {
    let config = format!("{CONFIG}{extra_config}");
    let mut files = vec![
        (".git-std.toml", config.as_str()),
        ("package.json", "{\"workspaces\":[\"a\",\"b\"]}"),
        ("a/package.json", A),
        ("b/package.json", B),
        ("package-lock.json", "{}"),
        (".npmrc", "workspace=a\n"),
    ];
    files.extend_from_slice(extra);
    let repo = repository(&files);
    let path = repo.path();
    git(path, &["commit", "--amend", "-m", "fix(a): change"]);
    if !release_a {
        git(path, &["tag", "-f", "a@1.0.0"]);
    }
    git(path, &["tag", "b@2.0.0"]);
    std::fs::write(path.join("b/change"), "new").unwrap();
    git(path, &["add", "b/change"]);
    git(path, &["commit", "-m", "feat(b): change"]);
    repo
}

#[test]
fn cross_package_versions_are_restored_before_sync() {
    for release_a in [true, false] {
        let repo = workspace(release_a, "", &[]);
        let expected = if release_a { "1.0.1" } else { "1.0.0" };
        let (output, _) = std_with_install(
            repo.path(),
            &["bump"],
            CROSS_WRITE,
            "cp a/package.json package-lock.json",
        );
        let errors = text(&output.stderr);
        assert!(output.status.success(), "{errors}");
        assert!(errors.contains(&format!("warning: a/package.json: another program changed the version to 2.1.0 — the bump wrote {expected} again")), "{errors}");
        assert_eq!(
            git(repo.path(), &["show", "HEAD:a/package.json"]),
            A.replace("1.0.0", expected)
        );
        assert_eq!(
            git(repo.path(), &["show", "HEAD:b/package.json"]),
            B.replace("2.0.0", "2.1.0")
        );
        assert_eq!(
            git(repo.path(), &["show", "HEAD:package-lock.json"]),
            A.replace("1.0.0", expected)
        );
        assert_eq!(git(repo.path(), &["status", "--porcelain"]), "");
        assert!(
            std_with(repo.path(), &["tag", "HEAD", "--dry-run"], "")
                .0
                .status
                .success()
        );
    }
}

#[test]
fn changed_layout_is_warned() {
    let repo = workspace(false, "", &[]);
    let action = "echo \"{ \\\"version\\\": \\\"$new\\\" }\" > ../a/package.json";
    let (output, _) = std_with(repo.path(), &["bump"], action);
    assert!(output.status.success(), "{output:?}");
    assert!(
        text(&output.stderr)
            .contains("warning: a/package.json changed and is not in the release commit")
    );
    assert_eq!(
        std::fs::read_to_string(repo.path().join("a/package.json")).unwrap(),
        "{ \"version\": \"1.0.0\" }\n"
    );
}

#[test]
fn sync_script_version_is_restored() {
    let repo = repository(&[("package.json", A), ("package-lock.json", "{}")]);
    git(repo.path(), &["commit", "--amend", "-m", "fix: change"]);
    let (output, _) = std_with_install(
        repo.path(),
        &["bump"],
        WRITE,
        "cp package.json package-lock.json; echo '{\"version\":\"9.9.9\"}' > package.json",
    );
    assert!(output.status.success(), "{output:?}");
    assert!(text(&output.stderr).contains(
        "warning: package.json: another program changed the version to 9.9.9 — the bump wrote 1.0.1 again"
    ));
    assert_eq!(
        git(repo.path(), &["show", "HEAD:package.json"]),
        A.replace("1.0.0", "1.0.1")
    );
}

#[test]
fn removed_version_stops_release() {
    let repo = workspace(false, "", &[]);
    let refs = git(repo.path(), &["for-each-ref"]);
    let (output, _) = std_with(repo.path(), &["bump"], "echo '{}' > ../a/package.json");
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(!text(&output.stderr).contains("the bump wrote"));
    assert!(text(&output.stderr).contains(
        "cannot write a/package.json: it has no version that the built-in update can replace"
    ));
    assert_eq!(git(repo.path(), &["for-each-ref"]), refs);
}

#[test]
fn hook_version_is_kept() {
    let repo = workspace(
        false,
        "",
        &[(
            ".githooks/post-version.hooks",
            "! echo '{\"version\":\"9.9.9\"}' > a/package.json; git add a/package.json\n",
        )],
    );
    let (output, _) = std_with(repo.path(), &["bump"], WRITE);
    assert!(output.status.success(), "{output:?}");
    assert!(!text(&output.stderr).contains("another program changed"));
    assert_eq!(
        git(repo.path(), &["show", "HEAD:a/package.json"]),
        A.replace("1.0.0", "9.9.9")
    );
}

#[test]
fn custom_entry_version_is_kept() {
    let repo = workspace(
        false,
        "[[packages.version_files]]\npath = '../a/package.json'\nregex = 'version\":\"([0-9.]+)'\n",
        &[],
    );
    let (output, _) = std_with(repo.path(), &["bump"], WRITE);
    assert!(output.status.success(), "{output:?}");
    assert!(!text(&output.stderr).contains("another program changed"));
    assert_eq!(
        git(repo.path(), &["show", "HEAD:a/package.json"]),
        A.replace("1.0.0", "2.1.0")
    );
}

#[test]
fn single_project_workspace_setting_is_handled() {
    let repo = repository(&[
        (
            "package.json",
            "{\"version\":\"1.0.0\",\"workspaces\":[\"a\"]}",
        ),
        ("a/package.json", A),
        (".npmrc", "workspace=a\n"),
        ("package-lock.json", "{}"),
    ]);
    git(repo.path(), &["commit", "--amend", "-m", "fix: change"]);
    let (output, _) = std_with(repo.path(), &["bump"], "exit 1");
    assert!(output.status.success(), "{output:?}");
    assert!(
        text(&output.stderr)
            .contains("package.json: npm version failed — using built-in version update")
    );
    assert_eq!(git(repo.path(), &["status", "--porcelain"]), "");
    assert!(git(repo.path(), &["show", "HEAD:package.json"]).contains("1.0.1"));
    assert_eq!(git(repo.path(), &["show", "HEAD:a/package.json"]), A);
}

#[test]
fn sync_script_version_of_a_package_is_restored() {
    let repo = workspace(true, "", &[]);
    let (output, _) = std_with_install(
        repo.path(),
        &["bump"],
        "echo \"{\\\"version\\\":\\\"$new\\\"}\" > package.json",
        "echo changed > package-lock.json; echo '{\"version\":\"9.9.9\"}' > a/package.json",
    );
    assert!(output.status.success(), "{output:?}");
    assert!(
        text(&output.stderr)
            .contains("warning: a/package.json: another program changed the version")
    );
    assert_eq!(
        git(repo.path(), &["show", "HEAD:a/package.json"]),
        A.replace("1.0.0", "1.0.1")
    );
}

#[test]
fn version_of_an_unreleased_root_is_restored() {
    let root = "{\"version\":\"3.0.0\",\"workspaces\":[\"a\",\"b\"]}";
    let repo = workspace(false, "", &[("package.json", root)]);
    git(repo.path(), &["tag", "-f", "v1.0.0"]);
    let (output, _) = std_with(
        repo.path(),
        &["bump"],
        "sed -i.bak 's/3\\.0\\.0/9.9.9/' ../package.json; rm ../package.json.bak",
    );
    assert!(output.status.success(), "{output:?}");
    assert!(
        text(&output.stderr)
            .contains("warning: package.json: another program changed the version to 9.9.9"),
        "{output:?}"
    );
    assert_eq!(
        std::fs::read_to_string(repo.path().join("package.json")).unwrap(),
        root
    );
}

#[test]
fn linked_manifest_of_an_unreleased_package_keeps_the_new_version() {
    let repo = workspace(
        false,
        "[[packages]]\nname = 'z'\npath = 'z'\n",
        &[("z/keep", "")],
    );
    let path = repo.path();
    std::os::unix::fs::symlink("../b/package.json", path.join("z/package.json")).unwrap();
    git(path, &["add", "z"]);
    git(path, &["commit", "-m", "chore(z): link"]);
    git(path, &["tag", "z@2.0.0"]);
    let action = "echo \"{\\\"version\\\":\\\"$new\\\"}\" > package.json";
    let (output, _) = std_with(path, &["bump"], action);
    assert!(output.status.success(), "{output:?}");
    assert!(
        !text(&output.stderr).contains("another program changed"),
        "{output:?}"
    );
    assert_eq!(
        git(path, &["show", "HEAD:b/package.json"]),
        B.replace("2.0.0", "2.1.0")
    );
}

#[test]
fn entry_for_another_field_does_not_keep_a_wrong_version() {
    let manifest = "{\"version\":\"1.0.0\",\"b\":\"2.0.0\"}\n";
    let repo = workspace(
        false,
        "[[packages.version_files]]\npath = '../a/package.json'\nregex = '\"b\":\"([0-9.]+)'\n",
        &[("a/package.json", manifest)],
    );
    let action =
        "echo \"{\\\"version\\\":\\\"$new\\\",\\\"b\\\":\\\"2.0.0\\\"}\" > ../a/package.json";
    let (output, _) = std_with(repo.path(), &["bump"], action);
    let errors = text(&output.stderr);
    assert!(output.status.success(), "{errors}");
    assert!(errors.contains("warning: a/package.json: another program changed the version to 2.1.0 — the bump wrote 1.0.0 again"), "{errors}");
    assert_eq!(
        git(repo.path(), &["show", "HEAD:a/package.json"]),
        manifest.replace("2.0.0", "2.1.0")
    );
    assert_eq!(git(repo.path(), &["status", "--porcelain"]), "");
}

#[test]
fn deleted_manifest_stops_release() {
    let repo = workspace(false, "", &[]);
    let refs = git(repo.path(), &["for-each-ref"]);
    let (output, _) = std_with(repo.path(), &["bump"], "rm ../a/package.json");
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(text(&output.stderr).contains("cannot read a/package.json"));
    assert_eq!(git(repo.path(), &["for-each-ref"]), refs);
}

#[test]
fn hook_version_of_a_single_project_is_kept() {
    let hook = "! echo '{\"version\":\"9.9.9\"}' > package.json; git add package.json\n";
    let repo = repository(&[("package.json", A), (".githooks/post-version.hooks", hook)]);
    git(repo.path(), &["commit", "--amend", "-m", "fix: change"]);
    let (output, _) = std_with(repo.path(), &["bump"], WRITE);
    assert!(output.status.success(), "{output:?}");
    assert!(!text(&output.stderr).contains("another program changed"));
    assert_eq!(
        git(repo.path(), &["show", "HEAD:package.json"]),
        A.replace("1.0.0", "9.9.9")
    );
}

#[test]
fn removed_version_stops_release_of_a_single_project() {
    let repo = repository(&[("package.json", A), ("package-lock.json", "{}")]);
    git(repo.path(), &["commit", "--amend", "-m", "fix: change"]);
    let refs = git(repo.path(), &["for-each-ref"]);
    let args = ["bump", "--format", "json"];
    let (output, _) = std_with_install(repo.path(), &args, WRITE, "echo '{}' > package.json");
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let result = text(&output.stdout);
    assert!(result.contains("GITSTD-IO-WRITE"), "{result}");
    assert!(
        result.contains("cannot write package.json: it has no version"),
        "{result}"
    );
    assert_eq!(git(repo.path(), &["for-each-ref"]), refs);
}

/// The unreleased package `z`, whose manifest is a link to `shared/base.json`.
fn workspace_with_a_link(extra_config: &str) -> tempfile::TempDir {
    let config = format!("{extra_config}[[packages]]\nname = 'z'\npath = 'z'\n");
    let repo = workspace(false, &config, &[("z/keep", ""), ("shared/base.json", A)]);
    let path = repo.path();
    std::os::unix::fs::symlink("../shared/base.json", path.join("z/package.json")).unwrap();
    git(path, &["add", "z"]);
    git(path, &["commit", "-m", "chore(z): link"]);
    git(path, &["tag", "z@1.0.0"]);
    repo
}

#[test]
fn warning_names_the_target_of_a_link() {
    let repo = workspace_with_a_link("");
    let action = format!("{WRITE}; echo '{{\"version\":\"9.9.9\"}}' > ../shared/base.json");
    let (output, _) = std_with(repo.path(), &["bump"], &action);
    assert!(output.status.success(), "{output:?}");
    let errors = text(&output.stderr);
    assert!(
        errors.contains("warning: shared/base.json: another program"),
        "{errors}"
    );
}

#[test]
fn entry_for_the_target_of_a_link_is_kept() {
    let repo = workspace_with_a_link(
        "[[packages.version_files]]\npath = '../shared/base.json'\nregex = 'version\":\"([0-9.]+)'\n",
    );
    let action = "echo \"{\\\"version\\\":\\\"$new\\\"}\" > package.json";
    let (output, _) = std_with(repo.path(), &["bump"], action);
    assert!(output.status.success(), "{output:?}");
    assert!(!text(&output.stderr).contains("another program changed"));
    assert_eq!(
        git(repo.path(), &["show", "HEAD:shared/base.json"]),
        A.replace("1.0.0", "2.1.0")
    );
}
