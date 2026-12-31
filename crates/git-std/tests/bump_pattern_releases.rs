mod version_file_support;
use version_file_support::{git, released, repository, std_command, succeeds};

fn fixture(file: &str, pattern: &str, content: &str) -> tempfile::TempDir {
    let config = format!("[[version_files]]\npath = '{file}'\nregex = '{pattern}'\n");
    repository(&[(".git-std.toml", &config), (file, content)])
}

#[test]
fn suffixes_and_non_version_values_release() {
    for (file, pattern, content, first, second) in [
        (
            "Dockerfile",
            r"app:(\d+\.\d+\.\d+)-alpine",
            "app:1.0.0-alpine",
            "app:1.1.0-rc.0-alpine",
            Some("app:1.1.0-rc.0-alpine"),
        ),
        (
            "Dockerfile",
            r"app:(\d+\.\d+\.\d+)",
            "app:1.0.0-alpine",
            "app:1.1.0-rc.0-alpine",
            None,
        ),
        (
            "README.md",
            r"version-(\d+\.\d+\.\d+)-blue",
            "version-1.0.0-blue",
            "version-1.1.0-rc.0-blue",
            Some("version-1.1.0-rc.0-blue"),
        ),
        (
            "meta.txt",
            r"v(\d+\.\d+\.\d+)\.tar\.gz",
            "v1.0.0.tar.gz",
            "v1.1.0-rc.0.tar.gz",
            Some("v1.1.0-rc.0.tar.gz"),
        ),
        (
            "meta.txt",
            r#""(v?[^"]+)""#,
            r#""v1.0.0""#,
            r#""1.1.0-rc.0""#,
            Some(r#""1.1.0-rc.1""#),
        ),
        (
            "meta.txt",
            r#"(dev|\d[^"]*)"#,
            "dev",
            "1.1.0-rc.0",
            Some("1.1.0-rc.1"),
        ),
        (
            "meta.txt",
            "version: (.*)",
            "version: \"1.0.0\"",
            "version: 1.1.0-rc.0",
            Some("version: 1.1.0-rc.1"),
        ),
        (
            "meta.txt",
            "(@VERSION@)",
            "@VERSION@",
            "1.1.0-rc.0",
            Some("1.1.0-rc.0"),
        ),
        (
            "Dockerfile",
            r"app:(\d+\.\d+)",
            "app:1.0-alpine",
            "app:1.1.0-rc.0-alpine",
            None,
        ),
    ] {
        let stable = fixture(file, pattern, content);
        succeeds(stable.path(), &["bump"]);
        assert_eq!(
            released(stable.path(), file),
            first.replace("1.1.0-rc.0", "1.1.0"),
            "{pattern}"
        );

        let repo = fixture(file, pattern, content);
        succeeds(repo.path(), &["bump", "--prerelease"]);
        assert_eq!(released(repo.path(), file), first, "{pattern}");
        git(
            repo.path(),
            &["commit", "--allow-empty", "-m", "feat: another"],
        );
        let refs = git(repo.path(), &["show-ref"]);
        let index = git(repo.path(), &["ls-files", "--stage"]);
        let output = std_command(repo.path(), &["bump", "--prerelease"]);
        if let Some(expected) = second {
            assert!(output.status.success(), "{pattern}: {output:?}");
            assert_eq!(released(repo.path(), file), expected);
        } else {
            assert_eq!(output.status.code(), Some(2), "{pattern}: {output:?}");
            assert_eq!(git(repo.path(), &["show-ref"]), refs);
            assert_eq!(git(repo.path(), &["ls-files", "--stage"]), index);
            assert_eq!(released(repo.path(), file), first);
        }
    }
}

#[test]
fn prerelease_cannot_be_partially_replaced() {
    let repo = fixture("meta.txt", r"(\d+\.\d+\.\d+)", "1.0.0");
    succeeds(repo.path(), &["bump", "--prerelease"]);
    git(
        repo.path(),
        &["commit", "--allow-empty", "-m", "feat: another"],
    );
    for args in [
        &["bump", "--stable"][..],
        &["bump", "--release-as", "2.0.0"],
    ] {
        let refs = git(repo.path(), &["show-ref"]);
        let index = git(repo.path(), &["ls-files", "--stage"]);
        let output = std_command(repo.path(), args);
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        assert_eq!(git(repo.path(), &["show-ref"]), refs);
        assert_eq!(git(repo.path(), &["ls-files", "--stage"]), index);
        assert_eq!(released(repo.path(), "meta.txt"), "1.1.0-rc.0");
    }
}

#[test]
fn cargo_member_is_written_before_pattern() {
    let config = "[[version_files]]\npath = 'm/Cargo.toml'\nregex = '(\\d+\\.\\d+\\.\\d+)'\n";
    let repo = repository(&[
        (".git-std.toml", config),
        ("Cargo.toml", "[workspace]\nmembers = ['m']\n"),
        ("m/Cargo.toml", "[package]\nname = 'm'\nversion = '1.0.0'\n"),
        ("m/src/lib.rs", ""),
    ]);
    for expected in ["1.1.0-rc.0", "1.1.0-rc.1"] {
        succeeds(repo.path(), &["bump", "--prerelease"]);
        assert!(released(repo.path(), "m/Cargo.toml").contains(expected));
        git(
            repo.path(),
            &["commit", "--allow-empty", "-m", "feat: another"],
        );
    }
}

#[test]
fn monorepo_current_versions_are_checked() {
    for package in [false, true] {
        let config = if package {
            "monorepo = true\n[[packages]]\nname = 'a'\npath = 'a'\n[[packages.version_files]]\npath = 'meta.txt'\nregex = '(\\d+)'\n"
        } else {
            "monorepo = true\n[[version_files]]\npath = 'meta.txt'\nregex = '(\\d+)'\n[[packages]]\nname = 'a'\npath = 'a'\n"
        };
        let file = if package { "a/meta.txt" } else { "meta.txt" };
        let repo = repository(&[
            (".git-std.toml", config),
            (file, "1.0.0"),
            ("a/VERSION", "1.0.0"),
        ]);
        let refs = git(repo.path(), &["show-ref"]);
        let index = git(repo.path(), &["ls-files", "--stage"]);
        for args in [&["bump"][..], &["bump", "--dry-run"]] {
            let output = std_command(repo.path(), args);
            assert_eq!(output.status.code(), Some(2), "{output:?}");
            assert_eq!(git(repo.path(), &["show-ref"]), refs);
            assert_eq!(git(repo.path(), &["ls-files", "--stage"]), index);
            assert_eq!(released(repo.path(), file), "1.0.0");
        }
    }
}

#[test]
fn root_query_ignores_package_pattern_write() {
    let config = "monorepo = true\n[[packages]]\nname = 'a'\npath = 'a'\n[[packages.version_files]]\npath = 'meta.txt'\nregex = '(\\d+)'\n";
    let repo = repository(&[
        (".git-std.toml", config),
        ("a/meta.txt", "1.0.0"),
        ("a/VERSION", "1.0.0"),
    ]);
    succeeds(repo.path(), &["version", "--next"]);
    succeeds(repo.path(), &["version", "--label"]);
}

#[test]
fn explicit_release_cannot_keep_old_prerelease() {
    let repo = fixture(
        "meta.txt",
        r"version: (\d+\.\d+\.\d+)",
        "version: 1.0.0-rc.1",
    );
    git(repo.path(), &["tag", "-d", "v1.0.0"]);
    git(repo.path(), &["tag", "v1.0.0-rc.1", "HEAD^"]);
    let refs = git(repo.path(), &["show-ref"]);
    let output = std_command(repo.path(), &["bump", "--release-as", "2.0.0"]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert_eq!(git(repo.path(), &["show-ref"]), refs);
    assert_eq!(released(repo.path(), "meta.txt"), "version: 1.0.0-rc.1");
}

#[test]
fn untagged_root_query_uses_version_from_file() {
    let config = "monorepo = true\n[[version_files]]\npath = 'meta.txt'\nregex = '(\\d+)'\n[[packages]]\nname = 'a'\npath = 'a'\n";
    let repo = repository(&[
        (".git-std.toml", config),
        ("VERSION", "1.0.0"),
        ("meta.txt", "1.0.0"),
        ("a/VERSION", "1.0.0"),
    ]);
    git(repo.path(), &["tag", "-d", "v1.0.0"]);
    let output = std_command(repo.path(), &["bump", "--dry-run"]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    for arg in ["--next", "--label"] {
        let output = std_command(repo.path(), &["version", arg]);
        assert_eq!(output.status.code(), Some(1), "{output:?}");
    }
}

#[test]
fn untagged_stable_uses_version_from_file() {
    let repo = fixture("meta.txt", r"(\d+)", "1.0.0");
    std::fs::write(repo.path().join("VERSION"), "1.0.0").unwrap();
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "-m", "chore: configure"]);
    git(repo.path(), &["tag", "-d", "v1.0.0"]);
    let refs = git(repo.path(), &["show-ref"]);
    let output = std_command(repo.path(), &["bump", "--stable"]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert_eq!(git(repo.path(), &["show-ref"]), refs);
    assert_eq!(released(repo.path(), "meta.txt"), "1.0.0");
}

/// Without a tag, the version in the files is the current version.
#[test]
fn untagged_project_stops_with_each_scheme() {
    for scheme in ["semver", "patch", "calver"] {
        for pattern in [r"version: (\d+)", "(version): (.*)"] {
            let config = format!(
                "scheme = '{scheme}'\n[[version_files]]\npath = 'meta.txt'\nregex = '{pattern}'\n"
            );
            let repo = repository(&[
                (".git-std.toml", &config),
                ("meta.txt", "version: 1.0.0"),
                ("VERSION", "1.0.0"),
            ]);
            git(repo.path(), &["tag", "-d", "v1.0.0"]);
            for (args, code) in [
                (&["bump", "--dry-run"][..], 2),
                (&["bump"], 2),
                (&["version", "--next"], 1),
                (&["version", "--label"], 1),
            ] {
                let output = std_command(repo.path(), args);
                assert_eq!(output.status.code(), Some(code), "{config}{output:?}");
                assert_eq!(released(repo.path(), "meta.txt"), "version: 1.0.0");
            }
        }
    }
}

#[test]
fn tagged_query_uses_the_current_version() {
    let repo = fixture("meta.txt", r"version: (\d+)", "version: 1.0.0");
    for arg in ["--next", "--label"] {
        let output = std_command(repo.path(), &["version", arg]);
        assert_eq!(output.status.code(), Some(1), "{output:?}");
    }
}

/// The release of the package writes this file, not the built-in update of the root.
#[test]
fn root_entry_for_the_manifest_of_a_package_is_checked() {
    let config = "monorepo = true\n[[version_files]]\npath = 'a/Cargo.toml'\nregex = 'version = .(\\d+)'\n[[packages]]\nname = 'a'\npath = 'a'\n";
    let repo = repository(&[
        (".git-std.toml", config),
        ("VERSION", "1.0.0"),
        ("Cargo.toml", "[workspace]\nmembers = ['a']\n"),
        ("a/Cargo.toml", "[package]\nname = 'a'\nversion = '1.0.0'\n"),
        ("a/src/lib.rs", ""),
    ]);
    let output = std_command(repo.path(), &["bump", "--dry-run"]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
}
