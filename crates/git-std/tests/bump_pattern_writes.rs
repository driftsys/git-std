mod version_file_support;
use version_file_support::{assert_stops_with, git, released, repository, std_command, succeeds};

const PARTIAL: &str = "the first capture group of the regex does not capture the whole version";

fn fixture(file: &str, pattern: &str, content: &str) -> tempfile::TempDir {
    let config = format!("[[version_files]]\npath = '{file}'\nregex = '{pattern}'\n");
    repository(&[(".git-std.toml", &config), (file, content)])
}

#[test]
fn incorrect_captures_stop() {
    for (pattern, content, cause) in [
        ("version: (.*?)", "version: 1.0.0", PARTIAL),
        (
            "(version): (.*)",
            "version: 1.0.0",
            "the first capture group of the regex captures 'version', which is not a version",
        ),
        (r"version: (\d+)", "version: 1.0.0", PARTIAL),
        (
            r"tag: (v\d+\.\d+\.\d+)",
            "tag: v1.0.0",
            "the first capture group of the regex captures 'v1.0.0', which is not a version",
        ),
        (r"version: (\d*?)", "version: 1.0.0", PARTIAL),
    ] {
        let repo = fixture("meta.txt", pattern, content);
        assert_stops_with(
            repo.path(),
            "meta.txt",
            "GITSTD-IO-WRITE",
            &format!("cannot update meta.txt: {cause}"),
        );
    }
}

#[test]
fn valid_captures_release() {
    for (pattern, content, expected) in [
        (
            "version = \"(.*)\"",
            "version = \"\"",
            "version = \"1.1.0\"",
        ),
        (
            r"version: (\d+\.\d+\.\d+)",
            "version: 1.0.0-rc.1",
            "version: 1.1.0-rc.1",
        ),
        ("version: (.*)", "version: 1.0.0 # x", "version: 1.1.0"),
        (
            r"v(\d+\.\d+\.\d+)",
            "app v1.0.0 and lib v1.0.0",
            "app v1.1.0 and lib v1.0.0",
        ),
        (r"version: (\d+\.\d+)", "version: 1.0", "version: 1.1.0"),
        ("version=(.*)", "version=", "version=1.1.0"),
        (
            r"app:(\d+\.\d+\.\d+)",
            "app:1.2.3-alpine",
            "app:1.3.0-alpine",
        ),
        (
            "version = \"([0-9.]+)",
            "version = \"1.0.0+rust\"",
            "version = \"1.1.0+rust\"",
        ),
    ] {
        let repo = fixture("meta.txt", pattern, content);
        if content.contains("-alpine") {
            succeeds(repo.path(), &["bump", "--release-as", "1.3.0"]);
        } else {
            succeeds(repo.path(), &["bump"]);
        }
        assert_eq!(released(repo.path(), "meta.txt"), expected);
    }
}

#[test]
fn second_write_stops() {
    for (pattern, content, args, expected) in [
        (
            r"version: (\d+\.\d+)",
            "version: 1.0",
            &["bump"][..],
            "version: 1.1.0",
        ),
        (
            r"(\d+\.\d+\.\d+)",
            "1.0.0",
            &["bump", "--prerelease"],
            "1.1.0-rc.0",
        ),
    ] {
        let repo = fixture("meta.txt", pattern, content);
        succeeds(repo.path(), args);
        assert_eq!(released(repo.path(), "meta.txt"), expected);
        git(
            repo.path(),
            &["commit", "--allow-empty", "-m", "feat: another"],
        );
        let refs = git(repo.path(), &["show-ref"]);
        let output = std_command(repo.path(), args);
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        assert!(String::from_utf8_lossy(&output.stderr).contains(PARTIAL));
        assert_eq!(git(repo.path(), &["show-ref"]), refs);
        assert_eq!(git(repo.path(), &["status", "--porcelain"]), "");
    }
}

#[test]
fn built_in_update_precedes_custom_write() {
    let repo = fixture(
        "Cargo.toml",
        r"(\d+\.\d+\.\d+)",
        "[package]\nname = 'a'\nversion = '1.0.0'\n",
    );
    for expected in ["1.1.0-rc.0", "1.1.0-rc.1"] {
        succeeds(repo.path(), &["bump", "--prerelease"]);
        assert!(released(repo.path(), "Cargo.toml").contains(&format!("version = '{expected}'")));
        git(
            repo.path(),
            &["commit", "--allow-empty", "-m", "feat: another"],
        );
    }
}

#[test]
fn anchored_version_file_accepts_prerelease() {
    let repo = fixture("VERSION", r"^(\d+\.\d+\.\d+)$", "1.0.0");
    succeeds(repo.path(), &["bump", "--prerelease"]);
    assert_eq!(released(repo.path(), "VERSION"), "1.1.0-rc.0");
    git(
        repo.path(),
        &["commit", "--allow-empty", "-m", "feat: another"],
    );
    succeeds(repo.path(), &["bump", "--prerelease"]);
    assert_eq!(released(repo.path(), "VERSION").trim(), "1.1.0-rc.1");
}

#[test]
fn only_released_packages_are_checked() {
    for (dir, should_stop) in [("a", true), ("n", false)] {
        let config = format!(
            "monorepo = true\n[[packages]]\nname = '{dir}'\npath = '{dir}'\n[[packages.version_files]]\npath = 'meta.txt'\nregex = 'version: (.*?)'\n"
        );
        let file = format!("{dir}/meta.txt");
        let repo = repository(&[
            (".git-std.toml", &config),
            (&file, "version: 1.0.0"),
            ("VERSION", "1.0.0"),
        ]);
        if !should_stop {
            git(repo.path(), &["tag", "n@1.0.0", "HEAD^"]);
        }
        if should_stop {
            let refs = git(repo.path(), &["show-ref"]);
            for args in [&["bump"][..], &["bump", "--dry-run"]] {
                let output = std_command(repo.path(), args);
                assert_eq!(output.status.code(), Some(2), "{output:?}");
                assert!(String::from_utf8_lossy(&output.stderr).contains(PARTIAL));
                assert_eq!(git(repo.path(), &["show-ref"]), refs);
                assert_eq!(git(repo.path(), &["status", "--porcelain"]), "");
            }
        } else {
            succeeds(repo.path(), &["bump"]);
        }
    }
}

#[test]
fn damaging_capture_after_built_in_update_stops() {
    let repo = fixture(
        "package.json",
        r#"version": "\d\.(.*?)"#,
        "{\"version\": \"1.0.0\"}",
    );
    std::fs::write(repo.path().join("pnpm-lock.yaml"), "").unwrap();
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "-m", "chore: configure"]);
    let refs = git(repo.path(), &["show-ref"]);
    let output = std_command(repo.path(), &["bump"]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stderr).contains(PARTIAL));
    assert_eq!(git(repo.path(), &["show-ref"]), refs);
    assert!(
        std::fs::read_to_string(repo.path().join("package.json"))
            .unwrap()
            .contains("1.1.0")
    );
}

#[test]
fn monorepo_root_stops_also_with_stable() {
    let config = "monorepo = true\n[[version_files]]\npath = 'meta.txt'\nregex = 'version: (.*?)'\n[[packages]]\nname = 'a'\npath = 'a'\n";
    let repo = repository(&[
        (".git-std.toml", config),
        ("meta.txt", "version: 1.0.0"),
        ("a/VERSION", "1.0.0"),
    ]);
    assert_stops_with(
        repo.path(),
        "meta.txt",
        "GITSTD-IO-WRITE",
        &format!("cannot update meta.txt: {PARTIAL}"),
    );
}

#[test]
fn nested_manifests_are_checked() {
    for (file, content) in [
        ("web/package.json", r#"{"version":"1.0.0"}"#),
        ("plugin/gradle.properties", "version=1.0.0"),
    ] {
        let repo = fixture(file, r"(\d+)", content);
        std::fs::write(repo.path().join("VERSION"), "1.0.0").unwrap();
        git(repo.path(), &["add", "."]);
        git(repo.path(), &["commit", "-m", "chore: configure"]);
        assert_stops_with(
            repo.path(),
            file,
            "GITSTD-IO-WRITE",
            &format!("cannot update {file}: {PARTIAL}"),
        );
    }
}

#[test]
fn version_queries_check_pattern_writes() {
    let repo = fixture("meta.txt", "version: (.*?)", "version: 1.0.0");
    for arg in ["--next", "--label"] {
        let output = std_command(repo.path(), &["version", arg]);
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        assert!(String::from_utf8_lossy(&output.stderr).contains(PARTIAL));
    }
    let output = succeeds(repo.path(), &["version", "--format", "json"]);
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["diagnostics"][0]["code"], "GITSTD-IO-WRITE");
    assert_eq!(json["diagnostics"][0]["severity"], "warning");
    assert!(json["next"].is_null());
    assert!(json["label"].is_null());
    git(repo.path(), &["tag", "-d", "v1.0.0"]);
    for arg in ["--next", "--label"] {
        let output = std_command(repo.path(), &["version", arg]);
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        assert!(String::from_utf8_lossy(&output.stderr).contains(PARTIAL));
    }
}
