//! Version files that Git ignores are not part of the release, so they do not have to be
//! valid.

mod version_file_support;

use version_file_support::*;

const INVALID: [(&str, &str); 6] = [
    ("Cargo.toml", "[package\nversion = \"1.0.0\"\n"),
    ("pyproject.toml", "[project\nversion = \"1.0.0\"\n"),
    ("project.toml", "version =\n"),
    ("package.json", "{\"version\": \"1.0.0\"\n"),
    ("deno.json", "{\"version\": \"1.0.0\"\n"),
    ("project.json", "{\"version\": \"1.0.0\"\n"),
];

/// The bump succeeds in each form, and leaves `file` as it is.
fn assert_ignored(repo: &std::path::Path, file: &str, content: &[u8]) {
    for args in [
        &["bump", "--dry-run"][..],
        &["bump", "--dry-run", "--format", "json"],
        &["bump", "--stable", "--dry-run"],
        &["bump"],
    ] {
        succeeds(repo, args);
        assert_eq!(std::fs::read(repo.join(file)).unwrap(), content, "{file}");
    }
    assert_eq!(git(repo, &["status", "--porcelain"]), "");
}

#[test]
fn an_ignored_file_that_is_not_valid_does_not_stop_the_bump() {
    for (file, content) in INVALID {
        let ignored = format!("{file}\n");
        let files = [
            (file, content),
            (".gitignore", &ignored),
            ("VERSION", "1.0.0\n"),
            // Only this file shows that the project uses Poetry.
            ("poetry.lock", ""),
        ];
        let repo = repository(&files);

        assert_ignored(repo.path(), file, content.as_bytes());

        assert_eq!(released(repo.path(), "VERSION"), "1.1.0\n");
    }
}

#[test]
fn an_ignored_file_of_a_member_or_a_package_does_not_stop_the_bump() {
    let monorepo = "monorepo = true\n[[packages]]\nname = \"a\"\npath = \"a\"\n";
    for (config, file) in [("", "m/Cargo.toml"), (monorepo, "a/package.json")] {
        let content = "{\"version\": \"1.0.0\",}\n";
        let files = [
            (".git-std.toml", config),
            (".gitignore", file),
            ("Cargo.toml", WORKSPACE),
            ("a/VERSION", "1.0.0\n"),
            (file, content),
        ];
        let repo = repository(&files);
        for args in [&["bump", "--dry-run"][..], &["bump"]] {
            succeeds(repo.path(), args);
        }
        let kept = std::fs::read_to_string(repo.path().join(file)).unwrap();
        assert_eq!(kept, content);
    }
}

#[test]
fn a_tracked_file_that_also_matches_gitignore_stops_the_bump() {
    for (file, content) in INVALID {
        let repo = repository(&[(file, content), ("VERSION", "1.0.0\n")]);
        std::fs::write(repo.path().join(".gitignore"), file).unwrap();
        git(repo.path(), &["add", "."]);
        git(repo.path(), &["commit", "--quiet", "-m", "chore: ignore"]);
        assert_stops(repo.path(), file);
    }
}

/// The bump would write it, and Git would then refuse to add it to the release.
#[test]
fn an_ignored_file_that_an_entry_updates_stops_the_bump() {
    let entry = "[[version_files]]\npath = \"package.json\"\nregex = '\"version\": \"(.*?)\"'\n";
    let files = [
        (".git-std.toml", entry),
        (".gitignore", "package.json\n"),
        ("VERSION", "1.0.0\n"),
        ("package.json", "{\"version\": \"1.0.0\"\n"),
    ];
    assert_stops(repository(&files).path(), "package.json");
}

/// The repository of the release does not ignore these files.
#[test]
fn a_member_in_a_submodule_or_outside_the_repository_stops_the_bump() {
    let content = "[package\nversion = \"1.0.0\"\n";
    let other = repository(&[("Cargo.toml", content)]);
    let source = other.path().to_str().unwrap();
    let workspace = "[workspace]\nmembers = [\"sub\"]\n[workspace.package]\nversion = \"1.0.0\"\n";
    let repo = repository(&[("Cargo.toml", workspace)]);
    let args = [
        "-c",
        "protocol.file.allow=always",
        "submodule",
        "--quiet",
        "add",
    ];
    git(repo.path(), &[&args[..], &[source, "sub"]].concat());
    git(
        repo.path(),
        &["commit", "--quiet", "-m", "chore: submodule"],
    );
    assert_stops(repo.path(), "sub/Cargo.toml");

    let parent = tempfile::tempdir().unwrap();
    std::fs::create_dir(parent.path().join("out")).unwrap();
    std::fs::write(parent.path().join("out/Cargo.toml"), content).unwrap();
    let repo = repository(&[("Cargo.toml", &workspace.replace("sub", "../out"))]);
    let inside = parent.path().join("repo");
    std::fs::rename(repo.path(), &inside).unwrap();
    assert_stops(&inside, "../out/Cargo.toml");
}
