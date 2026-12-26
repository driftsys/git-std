//! Release tags that the remote already has, with `git std bump --push`.

mod bump_push_support;

use std::path::Path;

use bump_push_support::{Fixture, MODES, bump, fixture, git, stderr};

#[test]
fn a_release_tag_on_another_object_of_the_remote_is_an_error() {
    for (config, tags) in MODES {
        for tag in tags.lines() {
            let Fixture { repo, remote, .. } = &fixture(config);
            let taken = format!("HEAD:refs/tags/{tag}");
            git(repo, &["push", "--quiet", "origin", &taken]);
            let before = git(remote, &["for-each-ref"]);

            let output = bump(repo, &["--push"]);

            assert_eq!(output.status.code(), Some(2), "{tag}: {output:?}");
            let text = stderr(&output);
            let (_, error) = text.split_once("cannot push to origin: ").unwrap();
            assert!(
                error.contains(&format!("the remote already has the tag {tag}")),
                "{text}"
            );
            assert_eq!(git(remote, &["for-each-ref"]), before);
            assert_eq!(git(repo, &["tag", "--points-at", "HEAD"]), tags);
        }
    }
}

/// Only a tag with this name on the remote is a problem, not a branch.
#[test]
fn a_branch_with_the_name_of_the_release_tag_is_no_problem() {
    let Fixture { repo, remote, .. } = &fixture("");
    git(repo, &["branch", "v1.1.0"]);
    git(
        repo,
        &["push", "--quiet", "origin", "HEAD:refs/heads/v1.1.0"],
    );

    let output = bump(repo, &["--push"]);

    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let refs = git(remote, &["for-each-ref", "--format", "%(refname)"]);
    assert_eq!(
        refs,
        "refs/heads/main\nrefs/heads/v1.1.0\nrefs/tags/v1.1.0\n"
    );
}

/// The push refspecs in the configuration must not replace or rename a ref.
#[test]
fn a_configured_refspec_does_not_apply() {
    for (config, tags) in MODES {
        for refspec in [
            "+refs/tags/*:refs/tags/*",
            "refs/tags/*:refs/tags/other/*",
            "+refs/heads/*:refs/heads/*",
        ] {
            let Fixture { repo, remote, .. } = &fixture(config);
            git(repo, &["config", "remote.origin.push", refspec]);
            git(
                repo,
                &["push", "--quiet", "origin", "HEAD:refs/tags/v1.1.0"],
            );
            let before = git(remote, &["for-each-ref"]);

            let output = bump(repo, &["--push"]);

            assert_eq!(output.status.code(), Some(2), "{refspec}: {output:?}");
            let error = "the remote already has the tag v1.1.0";
            assert!(stderr(&output).contains(error), "{output:?}");
            assert_eq!(git(remote, &["for-each-ref"]), before);

            let Fixture { repo, remote, .. } = &fixture(config);
            git(repo, &["config", "remote.origin.push", refspec]);
            assert_eq!(bump(repo, &["--push"]).status.code(), Some(0));
            assert_eq!(git(remote, &["tag"]), tags, "{refspec}");

            // The remote branch moves, so the next push is not a fast-forward.
            let tree = git(remote, &["mktree"]);
            let identity = ["-c", "user.name=Other", "-c", "user.email=other@test.com"];
            let commit = ["commit-tree", tree.trim(), "-m", "feat: other"];
            let other = git(remote, &[&identity[..], &commit].concat());
            git(remote, &["update-ref", "refs/heads/main", other.trim()]);
            std::fs::write(repo.join("a/file"), "newer\n").unwrap();
            git(repo, &["commit", "--quiet", "--all", "-m", "feat: more"]);
            assert_eq!(bump(repo, &["--push"]).status.code(), Some(2));
            assert_eq!(git(remote, &["rev-parse", "main"]), other, "{refspec}");
        }
    }
}

/// Git pushes to each push URL, so the tag must be free on all of them.
#[test]
fn each_push_url_is_checked() {
    let Fixture { _dir, repo, remote } = &fixture("");
    let second = _dir.path().join("second.git");
    std::fs::create_dir(&second).unwrap();
    git(&second, &["init", "--quiet", "--bare"]);
    git(
        repo,
        &["push", "--quiet", "../second.git", "HEAD:refs/tags/v1.1.0"],
    );
    for url in ["../remote.git", "../second.git"] {
        git(repo, &["config", "--add", "remote.origin.pushurl", url]);
    }

    let output = bump(&repo.join("a"), &["--push"]);

    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let error = "the remote already has the tag v1.1.0";
    assert!(stderr(&output).contains(error), "{output:?}");
    assert_eq!(git(remote, &["for-each-ref"]), "");
}

/// Two packages, with names of tags that differ from the default.
#[test]
fn each_release_tag_is_pushed_under_its_configured_name() {
    let config = "monorepo = true\n[versioning]\ntag_prefix = \"rel-\"\n\
        tag_template = \"{name}-v{version}\"\n\
        [[packages]]\nname = \"a\"\npath = \"a\"\n\
        [[packages]]\nname = \"b\"\npath = \"b\"\n";
    let released = ["a-v1.1.0", "b-v1.1.0", "rel-1.1.0"];
    for taken in [
        None,
        Some(released[0]),
        Some(released[1]),
        Some(released[2]),
    ] {
        let Fixture { repo, remote, .. } = &fixture(config);
        for tag in ["a-v1.0.0", "b-v1.0.0", "rel-1.0.0"] {
            git(repo, &["tag", tag, "HEAD~1"]);
        }
        std::fs::create_dir(repo.join("b")).unwrap();
        std::fs::write(repo.join("b/file"), "new\n").unwrap();
        git(repo, &["add", "."]);
        git(repo, &["commit", "--quiet", "-m", "feat: add b"]);
        if let Some(tag) = taken {
            let refspec = format!("HEAD:refs/tags/{tag}");
            git(repo, &["push", "--quiet", "origin", &refspec]);
        }
        let before = git(remote, &["for-each-ref"]);

        let output = bump(repo, &["--push"]);

        if let Some(tag) = taken {
            assert_eq!(output.status.code(), Some(2), "{tag}: {output:?}");
            let rejected = format!("the remote already has the tag {tag}");
            assert!(stderr(&output).contains(&rejected), "{output:?}");
            assert_eq!(git(remote, &["for-each-ref"]), before);
        } else {
            assert_eq!(output.status.code(), Some(0), "{output:?}");
            let tags = git(remote, &["tag"]);
            assert_eq!(tags.lines().collect::<Vec<_>>(), released);
        }
    }
}

/// A single package can have another prefix too.
#[test]
fn a_single_package_pushes_its_tag_with_the_configured_prefix() {
    let Fixture { repo, remote, .. } = &fixture("[versioning]\ntag_prefix = \"rel-\"\n");
    git(repo, &["tag", "rel-1.0.0", "HEAD~1"]);

    let output = bump(repo, &["--push"]);

    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(git(remote, &["tag"]), "rel-1.1.0\n");

    let Fixture { repo, remote, .. } = &fixture("[versioning]\ntag_prefix = \"rel-\"\n");
    git(repo, &["tag", "rel-1.0.0", "HEAD~1"]);
    assert_taken(repo, remote, "origin", "rel-1.1.0");
}

/// Put `tag` on another object of `remote`. The bump must then send nothing.
fn assert_taken(repo: &Path, remote: &Path, pushed_to: &str, tag: &str) {
    let source = repo.to_str().unwrap();
    let refspec = format!("HEAD:refs/tags/{tag}");
    git(remote, &["fetch", "--quiet", "--no-tags", source, &refspec]);
    let before = git(remote, &["for-each-ref"]);

    let output = bump(repo, &["--push", pushed_to]);

    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let error = format!("cannot push to {pushed_to}: the remote already has the tag {tag}");
    assert!(stderr(&output).contains(&error), "{output:?}");
    // The same push would fail again.
    assert!(!stderr(&output).contains("git push "), "{output:?}");
    assert_eq!(git(remote, &["for-each-ref"]), before);
}

fn assert_pushed(repo: &Path, remote: &Path, pushed_to: &str) {
    let output = bump(repo, &["--push", pushed_to]);
    let text = stderr(&output);
    assert!(text.contains(&format!("Pushed to {pushed_to}")), "{text}");
    assert_eq!(git(remote, &["tag"]), "v1.1.0\n");
}

/// Git can fetch from another repository than the one that it pushes to. Only
/// the second one matters.
#[test]
fn the_tag_is_looked_up_where_git_pushes_to() {
    let mirror = [
        ("url.../mirror.git.insteadOf", "../remote.git"),
        ("url.../remote.git.pushInsteadOf", "../remote.git"),
    ];
    let rewritten = [("url.../remote.git.pushInsteadOf", "../mirror.git")];
    for (settings, pushed_to) in [(&mirror[..], "origin"), (&rewritten, "../mirror.git")] {
        let prepare = || {
            let fixture = fixture("");
            for (name, value) in settings {
                git(&fixture.repo, &["config", name, value]);
            }
            fixture
        };
        let Fixture { repo, remote, .. } = &prepare();
        git(repo, &["init", "--quiet", "--bare", "../mirror.git"]);
        assert_taken(repo, remote, pushed_to, "v1.1.0");

        // The mirror does not exist.
        let Fixture { repo, remote, .. } = &prepare();
        assert_pushed(repo, remote, pushed_to);

        let Fixture { repo, remote, .. } = &prepare();
        git(repo, &["init", "--quiet", "--bare", "../mirror.git"]);
        let mirror = repo.join("../mirror.git");
        let source = ["fetch", "--quiet", "../repo", "HEAD:refs/tags/v1.1.0"];
        git(&mirror, &source);
        assert_pushed(repo, remote, pushed_to);
    }
}

#[test]
fn push_accepts_a_path() {
    let Fixture { repo, remote, .. } = &fixture("");
    assert_pushed(repo, remote, "../remote.git");

    let Fixture { repo, remote, .. } = &fixture("");
    assert_taken(repo, remote, "../remote.git", "v1.1.0");
}

/// An SSH key can have the right to push only.
#[cfg(unix)]
#[test]
fn the_lookup_does_not_need_the_right_to_fetch() {
    use std::os::unix::fs::PermissionsExt;

    let prepare = || {
        let fixture = fixture("");
        let ssh = fixture.repo.join(".git/ssh");
        let script = "#!/bin/sh\nfor last; do :; done\n\
            case $last in git-receive-pack*) eval \"$last\" ;; *) exit 1 ;; esac\n";
        std::fs::write(&ssh, script).unwrap();
        std::fs::set_permissions(&ssh, PermissionsExt::from_mode(0o755)).unwrap();
        let url = format!("ssh://host{}", fixture.remote.display());
        for (name, value) in [
            ("core.sshCommand", ssh.to_str().unwrap()),
            ("ssh.variant", "simple"),
            ("remote.origin.url", &url),
        ] {
            git(&fixture.repo, &["config", name, value]);
        }
        fixture
    };
    let Fixture { repo, remote, .. } = &prepare();
    assert_pushed(repo, remote, "origin");

    let Fixture { repo, remote, .. } = &prepare();
    assert_taken(repo, remote, "origin", "v1.1.0");
}

#[test]
fn a_push_url_that_does_not_exist_stops_the_push_to_the_others() {
    let Fixture { repo, remote, .. } = &fixture("");
    for url in ["../remote.git", "../missing.git"] {
        git(repo, &["config", "--add", "remote.origin.pushurl", url]);
    }

    let output = bump(repo, &["--push"]);

    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let text = stderr(&output);
    assert!(
        text.contains("cannot push to origin: ") && text.contains("missing.git"),
        "{text}"
    );
    assert_eq!(git(remote, &["for-each-ref"]), "");
}
