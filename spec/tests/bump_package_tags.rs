#[path = "../support/mod.rs"]
mod support;

use std::process::Command;
use support::TestRepo;

fn fixture(packages: &[(&str, &str, &str)]) -> TestRepo {
    let repo = TestRepo::new().with_config("monorepo = true\n");
    let paths: Vec<_> = packages.iter().map(|(path, _, _)| path).collect();
    repo.write(
        "deno.json",
        &format!(
            r#"{{"workspace":{}}}"#,
            serde_json::to_string(&paths).unwrap()
        ),
    );
    repo.write("VERSION", "1.0.0");
    for (path, name, version) in packages {
        repo.write(
            &format!("{path}/deno.json"),
            &format!(r#"{{"name":"{name}","version":"{version}"}}"#),
        );
    }
    repo.git(&["add", "."]);
    repo.git(&["commit", "-m", "chore: initialize"]);
    repo.create_tag("v1.0.0");
    for (path, _, _) in packages {
        repo.write(&format!("{path}/change"), "feature");
    }
    repo.git(&["add", "."]);
    repo.git(&["commit", "-m", "feat: change"]);
    repo.git(&["config", "core.ignorecase", "true"]);
    repo
}

fn stops(repo: &TestRepo, expected: &str) {
    let refs = repo.git(&["for-each-ref"]);
    for args in [&["bump"][..], &["bump", "--dry-run"]] {
        let output = Command::new(TestRepo::bin_path())
            .current_dir(repo.path())
            .args(args)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        assert_eq!(
            String::from_utf8_lossy(&output.stderr),
            format!("error: {expected}\n")
        );
        assert_eq!(repo.git(&["for-each-ref"]), refs);
        assert_eq!(repo.git(&["status", "--porcelain"]), "");
    }
}

#[test]
fn invalid_package_name_stops() {
    let repo = fixture(&[("a", "My Web", "1.0.0")]);
    stops(
        &repo,
        "'My Web@1.1.0' is not a valid tag name (change the name of the package, versioning.tag_template or versioning.tag_prefix)",
    );
}

#[test]
fn case_colliding_packages_stop() {
    let repo = fixture(&[("a", "Web", "1.0.0"), ("m", "web", "1.0.0")]);
    stops(
        &repo,
        "the package 'Web' and the package 'web' would get the tags 'Web@1.1.0' and 'web@1.1.0', which are one tag on a file system that ignores letter case (change the name of a package, versioning.tag_template or versioning.tag_prefix)",
    );
}

#[test]
fn renamed_case_package_stops() {
    for packed in [false, true] {
        let repo = fixture(&[("packages/web", "Web", "1.4.2")]);
        repo.git(&["tag", "web@1.4.2", "HEAD~"]);
        if packed {
            repo.git(&["pack-refs", "--all"]);
        }
        stops(
            &repo,
            "a release tag has the name of a directory and not the name of the package in it: 'Web' (tag 'web@1.4.2'). If it is the last release of the package, add a tag with the name of the package to the same commit and push this tag by its name. Otherwise, list all packages in [[packages]]. On this file system, the tag 'Web@1.4.2' cannot be added beside 'web@1.4.2', because they differ only in letter case: give the package 'Web' the name 'web', in its manifest or in [[packages]]",
        );
    }
}

fn configure(repo: &TestRepo, config: &str) {
    repo.write(".git-std.toml", config);
    repo.git(&["add", "."]);
    repo.git(&["commit", "-m", "chore: configure"]);
}

#[test]
fn root_tags_overlap() {
    let repo = fixture(&[("a", "one", "0.3.0")]);
    repo.git(&["reset", "--hard", "HEAD~"]);
    configure(
        &repo,
        "monorepo=true\n[versioning]\ntag_template='v{version}'",
    );
    repo.write("a/change", "fix");
    repo.git(&["add", "."]);
    repo.git(&["commit", "-m", "fix: change package"]);
    repo.write("root-change", "feature");
    repo.git(&["add", "."]);
    repo.git(&["commit", "-m", "feat: change root"]);
    stops(
        &repo,
        "the package 'one' (a) and the root would have the same tags: both tag prefixes are 'v' (change versioning.tag_template or versioning.tag_prefix)",
    );
}

#[test]
fn package_prefixes_overlap() {
    let repo = fixture(&[
        ("libs/core", "core", "1.0.0"),
        ("libs/core2", "core2", "1.0.0"),
    ]);
    repo.git(&["reset", "--hard", "HEAD~"]);
    configure(
        &repo,
        "monorepo=true\n[versioning]\ntag_template='{name}{version}'",
    );
    repo.create_tag("core1.0.0");
    repo.create_tag("core21.0.0");
    repo.write("libs/core/change", "fix");
    repo.git(&["add", "."]);
    repo.git(&["commit", "-m", "fix: change core"]);
    stops(
        &repo,
        "the tags of the package 'core2' (libs/core2) would also count as releases of the package 'core' (libs/core): the tag prefix 'core2' is the tag prefix 'core' followed by the start of a version (change versioning.tag_template or versioning.tag_prefix)",
    );
}

fn shared_directory(custom: bool) -> TestRepo {
    let repo = TestRepo::new();
    let mut config = "monorepo=true\n".to_string();
    for (name, version) in [("one", "1.0.0"), ("two", "2.0.0")] {
        config += &format!("[[packages]]\nname='{name}'\npath='lib'\n");
        if custom {
            config += &format!("[[packages.version_files]]\npath='{name}.txt'\nregex='(.*)'\n");
            repo.write(&format!("lib/{name}.txt"), version);
        }
    }
    if !custom {
        repo.write("lib/package.json", r#"{"version":"1.0.0"}"#);
    }
    repo.write(".git-std.toml", &config);
    repo.git(&["add", "."]);
    repo.git(&["commit", "-m", "chore: initialize"]);
    for tag in ["v1.0.0", "one@1.0.0", "two@2.0.0"] {
        repo.create_tag(tag);
    }
    repo.write("lib/change", "feature");
    repo.git(&["add", "."]);
    repo.git(&["commit", "-m", "feat: change"]);
    repo
}

#[test]
fn shared_builtin_file_stops() {
    let repo = shared_directory(false);
    stops(
        &repo,
        "the packages 'one' and 'two' have the same directory and would write different versions in lib/package.json: 1.1.0 and 2.1.0 (give each package its own directory)",
    );
}

#[test]
fn distinct_custom_files_release() {
    let repo = shared_directory(true);
    let output = Command::new(TestRepo::bin_path())
        .current_dir(repo.path())
        .args(["bump"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(repo.git(&["show", "HEAD:lib/one.txt"]), "1.1.0");
    assert_eq!(repo.git(&["show", "HEAD:lib/two.txt"]), "2.1.0");
}
