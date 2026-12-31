mod tag_support;
use tag_support::*;

#[test]
fn incomplete_history_refuses_without_tags() {
    for promisor in [false, true] {
        let r = repo("", "1.2.3", "chore(release): 1.2.3");
        if promisor {
            git(r.path(), &["config", "remote.origin.promisor", "true"]);
        } else {
            std::fs::write(
                r.path().join(".git/shallow"),
                format!("{}\n", git(r.path(), &["rev-parse", "HEAD"])),
            )
            .unwrap();
        }
        let o = tag(r.path(), &["HEAD"]);
        assert_eq!(o.status.code(), Some(1), "{o:?}");
        assert!(git(r.path(), &["tag", "-l"]).is_empty());
    }
}

#[test]
fn lfs_pointer_is_not_a_release_version() {
    let r = repo(
        "",
        "version https://git-lfs.github.com/spec/v1\noid sha256:0000\nsize 5\n",
        "chore(release): 1.2.3",
    );
    let o = tag(r.path(), &["HEAD"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&o.stderr).contains("LFS pointer"));
}

#[test]
fn inherited_cargo_versions_are_validated_from_target() {
    let r = repo("", "1.2.3", "chore: initial");
    std::fs::write(
        r.path().join("Cargo.toml"),
        "[workspace]\nmembers=['core']\n[workspace.package]\nversion='1.2.3'\n",
    )
    .unwrap();
    std::fs::create_dir(r.path().join("core")).unwrap();
    std::fs::write(
        r.path().join("core/Cargo.toml"),
        "[package]\nname='core'\nversion.workspace=true\n",
    )
    .unwrap();
    git(r.path(), &["add", "."]);
    git(r.path(), &["commit", "-m", "chore(release): 1.2.3"]);
    ok(tag(r.path(), &["HEAD", "--dry-run"]));
    std::fs::write(
        r.path().join("core/Cargo.toml"),
        "[package]\nname='core'\nversion='9.0.0'\n",
    )
    .unwrap();
    git(r.path(), &["add", "."]);
    git(r.path(), &["commit", "-m", "chore(release): 1.2.3"]);
    assert_eq!(tag(r.path(), &["HEAD"]).status.code(), Some(1));
    assert!(git(r.path(), &["tag", "-l"]).is_empty());
}

#[test]
fn colliding_package_templates_refuse_before_any_creation() {
    let r = repo(
        "monorepo=true\n[versioning]\ntag_template='v{version}'\n[[packages]]\nname='core'\npath='core'",
        "1.2.3",
        "chore: initial",
    );
    std::fs::create_dir(r.path().join("core")).unwrap();
    std::fs::write(r.path().join("core/VERSION"), "1.2.3").unwrap();
    git(r.path(), &["add", "."]);
    git(
        r.path(),
        &["commit", "-m", "chore(release): v1.2.3, core@1.2.3"],
    );
    let o = tag(r.path(), &["HEAD"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&o.stderr).contains("collide"));
    assert!(git(r.path(), &["tag", "-l"]).is_empty());
}

fn case_release() -> tempfile::TempDir {
    let r = repo(
        "monorepo=true\n[[packages]]\nname='Web'\npath='a'\n[[packages]]\nname='web'\npath='m'",
        "1.1.0",
        "chore: initial",
    );
    for path in ["a", "m"] {
        std::fs::create_dir(r.path().join(path)).unwrap();
        std::fs::write(r.path().join(path).join("VERSION"), "1.1.0").unwrap();
    }
    git(r.path(), &["config", "core.ignorecase", "true"]);
    git(r.path(), &["add", "."]);
    git(
        r.path(),
        &[
            "commit",
            "-m",
            "chore(release): v1.1.0, Web@1.1.0, web@1.1.0",
        ],
    );
    r
}

#[test]
fn case_colliding_tags_refuse_before_creation() {
    let r = case_release();
    for args in [&["HEAD"][..], &["HEAD", "--dry-run"]] {
        let o = tag(r.path(), args);
        assert_eq!(o.status.code(), Some(1), "{o:?}");
        assert!(String::from_utf8_lossy(&o.stderr).contains("tag 'Web@1.1.0' cannot be created: the tag 'web@1.1.0' differs only in letter case, in its name or in a directory of its name, and this file system ignores letter case"));
        assert!(git(r.path(), &["tag", "-l"]).is_empty());
    }
}

#[test]
fn existing_case_distinct_release() {
    let r = case_release();
    for name in ["v1.1.0", "Web@1.1.0", "web@1.1.0"] {
        git(r.path(), &["tag", "-a", name, "-m", "1.1.0"]);
        git(r.path(), &["pack-refs", "--all"]);
    }
    let refs = git(r.path(), &["for-each-ref"]);
    let output = tag(r.path(), &["HEAD"]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(git(r.path(), &["for-each-ref"]), refs);
    let output = tag(r.path(), &["HEAD", "--dry-run"]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        String::from_utf8_lossy(&output.stderr)
            .matches("already exists")
            .count(),
        3
    );
}

#[test]
fn selected_case_distinct_release() {
    let r = case_release();
    let output = tag(r.path(), &["HEAD", "--package", "Web"]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(git(r.path(), &["tag", "-l"]), "Web@1.1.0");
}

#[test]
fn packed_case_collision() {
    let r = repo(
        "monorepo=true\n[[packages]]\nname='Web'\npath='a'",
        "1.0.1",
        "chore: initial",
    );
    let dir = r.path();
    git(dir, &["config", "core.ignorecase", "true"]);
    git(dir, &["tag", "web@1.0.0"]);
    git(dir, &["pack-refs", "--all"]);
    let old = git(dir, &["rev-parse", "web@1.0.0"]);
    std::fs::create_dir(dir.join("a")).unwrap();
    std::fs::write(dir.join("a/VERSION"), "1.0.0").unwrap();
    git(dir, &["add", "."]);
    git(dir, &["commit", "-m", "chore(release): v1.0.1, Web@1.0.0"]);
    for args in [&["HEAD"][..], &["HEAD", "--package", "Web"]] {
        let output = tag(dir, args);
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("tag 'Web@1.0.0' cannot be created")
        );
        assert_eq!(git(dir, &["rev-parse", "web@1.0.0"]), old);
        assert_eq!(git(dir, &["tag", "-l"]), "web@1.0.0");
    }
}

fn directory_release() -> tempfile::TempDir {
    let r = repo(
        "monorepo=true\n[versioning]\ntag_template='{name}/v{version}'\n[[packages]]\nname='web'\npath='a'",
        "1.0.1",
        "chore: initial",
    );
    let dir = r.path();
    git(dir, &["config", "core.ignorecase", "true"]);
    git(dir, &["tag", "Web/v1.0.0"]);
    std::fs::create_dir(dir.join("a")).unwrap();
    std::fs::write(dir.join("a/VERSION"), "1.0.1").unwrap();
    git(dir, &["add", "."]);
    git(dir, &["commit", "-m", "chore(release): v1.0.1, web@1.0.1"]);
    r
}

#[test]
fn tag_directory_collision() {
    let r = directory_release();
    let dir = r.path();
    let output = tag(dir, &["HEAD"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stderr).contains("tag 'web/v1.0.1' cannot be created: Git would store it as 'Web/v1.0.1', because the directory 'Web/' is in refs/tags and this file system ignores letter case (run \"git pack-refs --all\"; if the directory is still there, it holds no tag and can be removed)"));
    assert_eq!(git(dir, &["tag", "-l"]), "Web/v1.0.0");
}

#[test]
fn packed_directory_release() {
    let r = directory_release();
    git(r.path(), &["pack-refs", "--all"]);
    ok(tag(r.path(), &["HEAD"]));
    assert!(
        git(r.path(), &["tag", "-l"])
            .lines()
            .any(|name| name == "web/v1.0.1")
    );
}

#[test]
fn selected_directory_collision() {
    let r = repo(
        "monorepo=true\n[versioning]\ntag_template='{name}/v{version}'\n[[packages]]\nname='Web'\npath='a'\n[[packages]]\nname='web'\npath='m'",
        "1.1.0",
        "chore: initial",
    );
    let dir = r.path();
    git(dir, &["config", "core.ignorecase", "true"]);
    for (path, version) in [("a", "1.0.1"), ("m", "2.0.1")] {
        std::fs::create_dir(dir.join(path)).unwrap();
        std::fs::write(dir.join(path).join("VERSION"), version).unwrap();
    }
    git(dir, &["add", "."]);
    git(
        dir,
        &[
            "commit",
            "-m",
            "chore(release): v1.1.0, Web@1.0.1, web@2.0.1",
        ],
    );
    let output = tag(dir, &["HEAD"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stderr).contains("tag 'Web/v1.0.1' cannot be created: the tag 'web/v2.0.1' differs only in letter case, in its name or in a directory of its name, and this file system ignores letter case"));
    assert!(git(dir, &["tag", "-l"]).is_empty());
    git(dir, &["tag", "-a", "Web/v1.0.1", "-m", "1.0.1"]);
    git(dir, &["pack-refs", "--all"]);
    ok(tag(dir, &["HEAD"]));
    assert!(
        git(dir, &["tag", "-l"])
            .lines()
            .any(|name| name == "web/v2.0.1")
    );
}

#[test]
fn only_root_tag_missing() {
    let r = case_release();
    for name in ["Web@1.1.0", "web@1.1.0"] {
        git(r.path(), &["tag", "-a", name, "-m", "1.1.0"]);
        git(r.path(), &["pack-refs", "--all"]);
    }
    ok(tag(r.path(), &["HEAD"]));
    assert!(
        git(r.path(), &["tag", "-l"])
            .lines()
            .any(|name| name == "v1.1.0")
    );
}

#[test]
fn case_sensitive_tag_plan() {
    let r = case_release();
    git(r.path(), &["config", "core.ignorecase", "false"]);
    let output = tag(r.path(), &["HEAD", "--dry-run"]);
    assert!(output.status.success(), "{output:?}");
}
