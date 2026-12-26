//! A TOML or JSON version file that the bump would write and that is not valid stops
//! `git std bump` before it changes anything.

mod version_file_support;

use std::path::Path;
use version_file_support::*;

const BROKEN: &str = "[package]\nname = \"n\"\nversion = \"1.0.0\"\nbroken =\n";
const MONOREPO: &str = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"a\"\n";

fn assert_stops(repo: &Path, file: &str) {
    let format = if file.ends_with(".toml") {
        "TOML"
    } else {
        "JSON"
    };
    let message = format!("cannot write {file}: it is not a valid {format} file");
    assert_stops_with(repo, file, "GITSTD-IO-WRITE", &message);
}

/// `--stable` does not write the files of a package.
fn assert_stops_without_stable(repo: &Path, file: &str) {
    for args in [&["bump"][..], &["bump", "--dry-run"]] {
        let output = std_command(repo, args);
        assert_eq!(output.status.code(), Some(2), "{file} {args:?}: {output:?}");
        let error = with_slashes(&text(&output.stderr));
        assert!(error.contains(&format!("cannot write {file}: ")), "{error}");
    }
    assert_eq!(git(repo, &["status", "--porcelain"]), "");
}

fn assert_stops_with(repo: &Path, file: &str, code: &str, expected: &str) {
    let state = || {
        let log = git(repo, &["log", "--all", "--format=%H %D"]);
        log + &git(repo, &["status", "--porcelain"])
    };
    let before = state();
    for args in [
        &["bump"][..],
        &["bump", "--dry-run"],
        &["bump", "--stable"],
        &["bump", "--stable", "--dry-run"],
    ] {
        let output = std_command(repo, args);
        assert_eq!(output.status.code(), Some(2), "{file} {args:?}: {output:?}");
        let error = with_slashes(&text(&output.stderr));
        assert!(error.contains(expected), "{args:?}: {error}");
        assert_eq!(state(), before, "{file} {args:?}");
    }
    for args in [
        &["bump", "--format", "json"][..],
        &["bump", "--dry-run", "--format", "json"],
    ] {
        let output = std_command(repo, args);
        assert_eq!(output.status.code(), Some(2), "{file} {args:?}: {output:?}");
        let document: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let diagnostic = &document["diagnostics"][0];
        assert_eq!(diagnostic["code"], code, "{document}");
        let message = with_slashes(diagnostic["message"].as_str().unwrap());
        assert_eq!(message, expected, "{document}");
        assert_eq!(state(), before, "{file} {args:?}");
    }
}

/// Without a tag, the current version comes from the file, so the plan must not hide the
/// cause.
#[test]
fn a_stable_bump_without_a_tag_names_the_file() {
    let repo = repository(&[("Cargo.toml", BROKEN)]);
    for tag in git(repo.path(), &["tag", "--list"]).lines() {
        git(repo.path(), &["tag", "--delete", tag]);
    }
    let output = std_command(repo.path(), &["bump", "--stable"]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let error = with_slashes(&text(&output.stderr));
    assert!(error.contains("cannot write Cargo.toml: "), "{error}");
}

#[test]
fn a_file_of_the_project_stops_the_bump() {
    for (file, content) in [
        ("Cargo.toml", BROKEN),
        ("Cargo.toml", "[package\nversion = \"1.0.0\"\n"),
        (
            "pyproject.toml",
            "[project]\nversion = \"1.0.0\"\nbroken =\n",
        ),
        ("project.toml", "version = \"1.0.0\"\nversion = \"1.0.0\"\n"),
    ] {
        let repo = repository(&[(file, content), ("VERSION", "1.0.0\n")]);
        assert_stops(repo.path(), file);
    }
}

#[test]
fn a_json_file_that_is_not_valid_stops_the_bump() {
    for content in [
        "{\"version\": \"1.0.0\"",
        "{\"version\": \"1.0.0\"}}",
        "{\"version\": \"1.0.0\", \"name\": }",
        "{\n<<<<<<< a\n\"version\": \"1.0.0\"\n=======\n\"version\": \"1.0.1\"\n>>>>>>> b\n}",
    ] {
        for file in ["deno.json", "deno.jsonc", "project.json"] {
            let repo = repository(&[(file, content), ("VERSION", "1.0.0\n")]);
            assert_stops(repo.path(), file);
        }
    }
    let config = [
        (".git-std.toml", MONOREPO),
        ("a/deno.json", "{\"version\": \"1.0.0\""),
    ];
    assert_stops_without_stable(repository(&config).path(), "a/deno.json");
}

#[test]
fn a_valid_json_file_does_not_stop_the_bump() {
    for content in [
        "",
        "[{\"version\": \"1.0.0\"}]",
        "{}",
        "// c\n{\"a\": 1 'b': 2, c: [3,],}",
        "\u{feff}{}",
    ] {
        for file in ["deno.json", "deno.jsonc", "project.json"] {
            let repo = repository(&[(file, content), ("VERSION", "1.0.0\n")]);
            for args in [&["bump", "--stable", "--dry-run"][..], &["bump"]] {
                succeeds(repo.path(), args);
            }
            assert_eq!(released(repo.path(), file), content);
        }
    }
}

/// The new commit changes only `a` and `m`, so the package `n` is not released.
#[test]
fn a_package_that_is_not_released_does_not_stop_the_bump() {
    let config = format!("{MONOREPO}[[packages]]\nname = \"n\"\npath = \"n\"\n");
    let workspace = "[workspace]\nmembers = [\"a\", \"n\"]\n\
                     [workspace.package]\nversion = \"1.0.0\"\n";
    for (file, content) in [
        ("n/Cargo.toml", BROKEN),
        (
            "n/pyproject.toml",
            "[project]\nversion = \"1.0.0\"\nbroken =\n",
        ),
        ("n/deno.json", "{\"version\": \"1.0.0\""),
    ] {
        for args in [&["bump"][..], &["bump", "--package", "a"]] {
            let repo = repository(&[
                (".git-std.toml", &config),
                ("Cargo.toml", workspace),
                ("a/VERSION", "1.0.0\n"),
                (file, content),
            ]);
            let path = repo.path();
            git(path, &["tag", "n@1.0.0", "v1.0.0"]);
            succeeds(path, &[args, &["--dry-run"]].concat());

            succeeds(path, args);

            assert_eq!(released(path, "a/VERSION"), "1.1.0\n");
            assert_eq!(released(path, file), content);
            git(path, &["rev-parse", "a@1.1.0"]);
        }
    }

    let repo = repository(&[
        (".git-std.toml", &config),
        ("Cargo.toml", workspace),
        ("n/deno.json", "{\"version\": \"1.0.0\""),
    ]);
    // This bump writes no file of a package.
    succeeds(repo.path(), &["bump", "--stable"]);
}

/// The bump of a package does not write the files of the root.
#[test]
fn a_root_that_is_not_released_does_not_stop_the_bump() {
    let repo = repository(&[
        (".git-std.toml", MONOREPO),
        ("a/VERSION", "1.0.0\n"),
        ("pyproject.toml", "[project]\nbroken =\n"),
    ]);
    let path = repo.path();
    git(path, &["tag", "--force", "v1.0.0"]);
    let output = std_command(path, &["bump", "--package", "a"]);
    let is_root_released = !git(path, &["tag", "--list", "v1.0.1", "v1.1.0"]).is_empty();
    assert!(output.status.success() && !is_root_released, "{output:?}");
    assert_eq!(released(path, "a/VERSION"), "1.1.0\n");
}

#[test]
fn nothing_to_bump_is_not_an_error() {
    let repo = repository(&[("Cargo.toml", BROKEN)]);
    git(repo.path(), &["tag", "--force", "v1.0.0"]);
    succeeds(repo.path(), &["bump"]);
}

#[test]
fn a_file_of_a_member_or_a_package_stops_the_bump() {
    let member = [("Cargo.toml", WORKSPACE), ("n/Cargo.toml", BROKEN)];
    assert_stops(repository(&member).path(), "n/Cargo.toml");
    let workspace = "[workspace]\nmembers = [\"a\"]\n[workspace.package]\nversion = \"1.0.0\"\n";
    let package = [
        (".git-std.toml", MONOREPO),
        ("Cargo.toml", workspace),
        ("a/Cargo.toml", BROKEN),
    ];
    assert_stops(repository(&package).path(), "a/Cargo.toml");
    let undiscovered = [
        (".git-std.toml", "monorepo = true\n"),
        ("Cargo.toml", WORKSPACE),
        ("m/Cargo.toml", INHERITED),
        ("n/Cargo.toml", BROKEN),
    ];
    assert_stops(repository(&undiscovered).path(), "n/Cargo.toml");
}

#[test]
fn a_file_that_is_also_not_utf8_stops_the_bump() {
    let repo = repository(&[("VERSION", "1.0.0\n")]);
    let path = repo.path();
    let content = [BROKEN.as_bytes(), b"# \xff\n"].concat();
    std::fs::write(path.join("Cargo.toml"), content).unwrap();
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", "feat: crate"]);
    let message = "cannot read Cargo.toml: stream did not contain valid UTF-8";
    assert_stops_with(path, "Cargo.toml", "GITSTD-IO-READ", message);

    let repo = repository(&[("VERSION", "1.0.0\n")]);
    let path = repo.path();
    let content = b"{\"version\": \"1.0.0\", \"n\": \"\xff\"";
    std::fs::write(path.join("deno.json"), content).unwrap();
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", "feat: deno"]);
    let message = "cannot read deno.json: stream did not contain valid UTF-8";
    assert_stops_with(path, "deno.json", "GITSTD-IO-READ", message);

    // A file that cannot be read stops the bump also if its package is not released.
    let config = format!("{MONOREPO}[[packages]]\nname = \"n\"\npath = \"n\"\n");
    let repo = repository(&[(".git-std.toml", &config), ("a/VERSION", "1.0.0\n")]);
    let path = repo.path();
    let content = [BROKEN.as_bytes(), b"# \xff\n"].concat();
    std::fs::write(path.join("n/Cargo.toml"), content).unwrap();
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", "chore: crate"]);
    git(path, &["tag", "n@1.0.0"]);
    let message = "cannot read n/Cargo.toml: stream did not contain valid UTF-8";
    assert_stops_with(path, "n/Cargo.toml", "GITSTD-IO-READ", message);
}

/// The bump does not write the manifest of a private crate.
#[test]
fn a_private_crate_does_not_stop_the_bump() {
    let inherited = "[package]\nname = \"n\"\nversion = \"1.0.0\"\n\
                     publish.workspace = true\nbroken =\n";
    for (root, member) in [
        (WORKSPACE.to_string(), format!("{BROKEN}publish = false\n")),
        (format!("{WORKSPACE}publish = false\n"), inherited.into()),
        (
            WORKSPACE.to_string(),
            format!("{PACKAGE}rust-version = 1.75.0\npublish = false\n"),
        ),
    ] {
        let repo = repository(&[("Cargo.toml", &root), ("n/Cargo.toml", &member)]);
        let path = repo.path();

        succeeds(path, &["bump"]);

        assert_eq!(released(path, "Cargo.toml"), root.replace("1.0.0", "1.1.0"));
        assert_eq!(released(path, "n/Cargo.toml"), member);
    }
}

/// The bump writes the version of the root and of a package also with `publish = false`.
#[test]
fn a_private_root_or_package_stops_the_bump() {
    let private = format!("{BROKEN}publish = false\n");
    assert_stops(repository(&[("Cargo.toml", &private)]).path(), "Cargo.toml");
    let package = [(".git-std.toml", MONOREPO), ("a/Cargo.toml", &private)];
    assert_stops_without_stable(repository(&package).path(), "a/Cargo.toml");
}

const TEMPLATE: &str = "[package]\nname = {{ name }}\nversion = \"1.0.0\"\n";

fn entry(path: &str) -> String {
    format!("version_files = [{{ path = \"{path}\", regex = 'version = \"(.*)\"' }}]\n")
}

/// Bump, and check that the entry in `config` wrote the version into `file`.
fn assert_entry_updates(config: &str, others: &[(&str, &str)], file: &str) {
    let files = [&[(".git-std.toml", config), (file, TEMPLATE)], others].concat();
    let repo = repository(&files);

    succeeds(repo.path(), &["bump"]);

    let expected = TEMPLATE.replace("1.0.0", "1.1.0");
    assert_eq!(released(repo.path(), file), expected, "{config}");
}

/// The entry does not need the structure of the file, for example of a template.
#[test]
fn a_file_that_an_entry_updates_does_not_stop_the_bump() {
    assert_entry_updates(&entry("Cargo.toml"), &[], "Cargo.toml");
    let workspace = ("Cargo.toml", WORKSPACE);
    for path in ["n/Cargo.toml", "*/Cargo.toml", "{m,n}/Cargo.toml"] {
        assert_entry_updates(&entry(path), &[workspace], "n/Cargo.toml");
    }

    let without_match = entry("Cargo.toml").replace("version =", "other =");
    let repo = repository(&[(".git-std.toml", &without_match), ("Cargo.toml", TEMPLATE)]);
    assert_stops(repo.path(), "Cargo.toml");
}

/// The root also gets a new version, and its workspace lists the crate.
#[test]
fn a_file_that_an_entry_of_a_package_updates_does_not_stop_the_bump() {
    for (file, path) in [
        ("a/Cargo.toml", "Cargo.toml"),
        ("a/sub/Cargo.toml", "sub/Cargo.toml"),
        ("a/sub/Cargo.toml", "*/Cargo.toml"),
    ] {
        let member = file.trim_end_matches("/Cargo.toml");
        let workspace = format!(
            "[workspace]\nmembers = [\"{member}\"]\n[workspace.package]\nversion = \"1.0.0\"\n"
        );
        let config = format!("{MONOREPO}{}", entry(path));
        assert_entry_updates(&config, &[("Cargo.toml", &workspace)], file);
    }
}

/// The version of the project would stay as it is.
#[test]
fn an_entry_for_another_value_does_not_prevent_the_stop() {
    let dependency = "[dependencies]\ndep = \"1.0.0\"\n";
    for (file, project) in [
        ("Cargo.toml", TEMPLATE),
        (
            "Cargo.toml",
            "[package]\nversion = \"1.0.0\"\nrust-version = 1.75.0\n",
        ),
        (
            "Cargo.toml",
            "[package]\nversion = \"1.0.0\"\nbuilt = 2020-13-45\n",
        ),
        ("Cargo.toml", "[package]\nversion = 1.0.0\n"),
        (
            "pyproject.toml",
            "[project]\nname = {{ name }}\nversion = \"1.0.0\"\n",
        ),
        (
            "pyproject.toml",
            "[tool.poetry]\nname = {{ name }}\nversion = \"1.0.0\"\n",
        ),
        ("project.toml", "name = {{ name }}\nversion = \"1.0.0\"\n"),
    ] {
        let config =
            format!("version_files = [{{ path = \"{file}\", regex = 'dep = \"(.*)\"' }}]\n");
        let manifest = format!("{project}{dependency}");
        let repo = repository(&[(".git-std.toml", &config), (file, &manifest)]);
        assert_stops(repo.path(), file);
    }
}

#[test]
fn an_entry_that_writes_the_version_of_an_invalid_file_is_enough() {
    for (file, regex, content) in [
        (
            "deno.json",
            "\"version\": \"(.*?)\"",
            "{\"version\": \"1.0.0\", {{ x }}}\n",
        ),
        (
            "Cargo.toml",
            "(?m)^version = (.*)",
            "[package]\nversion = 1.0.0\n",
        ),
        (
            "project.toml",
            "version = \"(.*)\"",
            "x = 1.2.3\nversion = \"1.0.0\"\n",
        ),
    ] {
        let config = format!("version_files = [{{ path = \"{file}\", regex = '{regex}' }}]\n");
        let repo = repository(&[(".git-std.toml", &config), (file, content)]);

        succeeds(repo.path(), &["bump"]);

        assert_eq!(
            released(repo.path(), file),
            content.replace("1.0.0", "1.1.0")
        );
    }
}

/// The entry of the root writes the file of the package only if the root is released.
#[test]
fn an_entry_of_the_root_for_the_file_of_a_package() {
    let config = format!(
        "monorepo = true\n{}{}",
        entry("a/Cargo.toml"),
        "[[packages]]\nname = \"a\"\npath = \"a\"\n"
    );
    for content in [PACKAGE, TEMPLATE] {
        let repo = repository(&[(".git-std.toml", &config), ("a/Cargo.toml", content)]);
        git(repo.path(), &["tag", "--force", "a@1.4.0", "a@1.0.0"]);

        succeeds(repo.path(), &["bump"]);

        // The root writes after the package.
        let expected = content.replace("1.0.0", "1.1.0");
        assert_eq!(released(repo.path(), "a/Cargo.toml"), expected);
        git(repo.path(), &["rev-parse", "a@1.5.0"]);
    }

    let repo = repository(&[(".git-std.toml", &config), ("a/Cargo.toml", TEMPLATE)]);
    git(repo.path(), &["tag", "--force", "v1.0.0"]);
    assert_stops_without_stable(repo.path(), "a/Cargo.toml");
}
