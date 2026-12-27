//! `git std init` keeps the hook scripts that it did not write (#793).

mod init_support;

use init_support::{MARKER, git, init, read, repository, write};

const SCRIPT: &str = "#!/bin/sh\n./scripts/lint.sh\n";

#[test]
fn a_script_of_a_selected_hook_stays() {
    let repo = repository(&[("README.md", "# A\n")]);
    let root = repo.path();
    write(root, ".githooks/pre-commit", SCRIPT);

    let (code, messages) = init(root, "pre-commit", &[]);

    assert_eq!(code, 0, "{messages}");
    assert_eq!(read(root, ".githooks/pre-commit"), SCRIPT);
    assert!(!root.join(".githooks/pre-commit.off").exists());
    let warning = "warning: .githooks/pre-commit is not a git-std shim: the pre-commit hook stays \
                   as it is (to use the shim, rename or delete .githooks/pre-commit and run \
                   'git std init' again)\n";
    assert_eq!(messages.matches(warning).count(), 1, "{messages}");
    assert!(!messages.contains("pre-commit  "), "{messages}");
    let staged = git(root, &["diff", "--cached", "--name-only"]);
    assert!(!staged.contains(".githooks/pre-commit\n"), "{staged}");
    // The other steps of the setup are complete.
    assert!(root.join(".githooks/commit-msg.off").exists());
    assert!(read(root, "README.md").contains(MARKER));
}

#[test]
fn a_script_of_a_hook_that_is_not_selected_stays() {
    let repo = repository(&[]);
    let root = repo.path();
    write(root, ".githooks/pre-push", SCRIPT);

    let (code, messages) = init(root, "none", &[]);

    assert_eq!(code, 0, "{messages}");
    assert_eq!(read(root, ".githooks/pre-push"), SCRIPT);
    assert!(!root.join(".githooks/pre-push.off").exists());
    assert!(
        messages.contains("warning: .githooks/pre-push is not a git-std shim"),
        "{messages}"
    );
}

#[test]
fn a_disabled_script_stays_and_the_other_file_too() {
    for has_shim in [false, true] {
        let repo = repository(&[]);
        let root = repo.path();
        write(root, ".githooks/pre-push.off", SCRIPT);
        let shim = "#!/bin/bash\nexec git std hook run pre-push -- \"$@\"\n";
        if has_shim {
            write(root, ".githooks/pre-push", shim);
        }

        for selected in ["none", "pre-push"] {
            let (code, messages) = init(root, selected, &[]);

            assert_eq!(code, 0, "{messages}");
            assert_eq!(read(root, ".githooks/pre-push.off"), SCRIPT);
            assert_eq!(root.join(".githooks/pre-push").exists(), has_shim);
            if has_shim {
                assert_eq!(read(root, ".githooks/pre-push"), shim);
            }
            // The file is the script of the user, so the advice is not only to delete it.
            let warning = ".githooks/pre-push.off is not a git-std shim: the pre-push hook stays \
                           as it is (to use the shim, rename or delete .githooks/pre-push.off \
                           and run 'git std init' again)";
            assert!(messages.contains(warning), "{messages}");
        }
    }
}

#[test]
fn one_warning_names_both_scripts_of_a_hook() {
    let repo = repository(&[]);
    let root = repo.path();
    write(root, ".githooks/pre-push", SCRIPT);
    write(root, ".githooks/pre-push.off", "#!/bin/sh\nexit 1\n");

    let (code, messages) = init(root, "all", &[]);

    assert_eq!(code, 0, "{messages}");
    assert_eq!(read(root, ".githooks/pre-push"), SCRIPT);
    assert_eq!(read(root, ".githooks/pre-push.off"), "#!/bin/sh\nexit 1\n");
    let warning = "warning: .githooks/pre-push and .githooks/pre-push.off are not git-std shims";
    assert!(messages.contains(warning), "{messages}");
    assert_eq!(messages.matches("warning: ").count(), 1, "{messages}");
}

#[test]
fn a_script_that_only_mentions_the_shim_stays() {
    let shim = "exec git std hook run pre-commit -- \"$@\"\n";
    for script in [
        // The user added a command.
        format!("#!/bin/bash\n# Managed by git-std — do not edit.\nmake lint\n{shim}"),
        // The user changed the command.
        format!(
            "#!/bin/bash\n{}",
            shim.replace("\"$@\"", "\"$@\" 2>&1 | tee -a hook.log")
        ),
        format!(
            "#!/bin/bash\n{}",
            shim.replace("\"$@\"", "\"$@\" || ./notify.sh; make lint")
        ),
        format!("#!/bin/bash\n{}", shim.replace(" -- \"$@\"", "")),
        format!("#!/bin/bash\n{shim}{shim}"),
        // The shim of another hook.
        "#!/bin/bash\nexec git std hook run pre-commit-x -- \"$@\"\n".to_owned(),
        "#!/bin/bash\nexec git std hook run commit-msg -- \"$@\"\n".to_owned(),
        // No command.
        "#!/bin/bash\n# Managed by git-std — do not edit.\n".to_owned(),
        String::new(),
    ] {
        let repo = repository(&[]);
        write(repo.path(), ".githooks/pre-commit", &script);

        let (code, messages) = init(repo.path(), "pre-commit", &[]);

        assert_eq!(code, 0, "{messages}");
        assert_eq!(read(repo.path(), ".githooks/pre-commit"), script);
    }
}

#[test]
fn force_replaces_a_script_and_names_it() {
    let repo = repository(&[]);
    let root = repo.path();
    let scripts = [
        "pre-commit",
        "pre-push",
        "post-merge.off",
        "commit-msg",
        "commit-msg.off",
    ];
    for name in scripts {
        write(root, &format!(".githooks/{name}"), SCRIPT);
    }

    let (code, messages) = init(root, "pre-commit,post-merge", &["--force"]);

    assert_eq!(code, 0, "{messages}");
    for (hook, shim, removed) in [
        ("pre-commit", "pre-commit", "pre-commit.off"),
        ("pre-push", "pre-push.off", "pre-push"),
        ("post-merge", "post-merge", "post-merge.off"),
        ("commit-msg", "commit-msg.off", "commit-msg"),
    ] {
        let content = read(root, &format!(".githooks/{shim}"));
        let command = format!("exec git std hook run {hook} ");
        assert!(content.contains(&command), "{shim}: {content}");
        assert!(!root.join(".githooks").join(removed).exists(), "{removed}");
    }
    for name in scripts {
        let warning = format!("warning: replaced .githooks/{name}, which was not a git-std shim\n");
        assert!(messages.contains(&warning), "{messages}");
    }
    assert_eq!(messages.matches("warning: ").count(), 5, "{messages}");
}

#[test]
fn a_shim_of_an_older_version_is_replaced() {
    let current = {
        let repo = repository(&[]);
        init(repo.path(), "pre-commit", &[]);
        read(repo.path(), ".githooks/pre-commit")
    };
    let header = "# Managed by git-std — do not edit.\n\
                  # Configure commands in .githooks/pre-commit.hooks\n";
    for older in [
        "#!/bin/bash\nexec git std hooks run pre-commit -- \"$@\"\n".to_owned(),
        format!("#!/bin/bash\n{header}exec git std hooks run pre-commit -- \"$@\"\n"),
        // The line ends of a checkout on Windows.
        current.replace('\n', "\r\n"),
    ] {
        for (selected, new, stale) in [
            ("pre-commit", "pre-commit", "pre-commit.off"),
            ("none", "pre-commit.off", "pre-commit"),
        ] {
            for name in [new, stale] {
                let repo = repository(&[]);
                let root = repo.path();
                write(root, &format!(".githooks/{name}"), &older);

                let (code, messages) = init(root, selected, &[]);

                assert_eq!(code, 0, "{messages}");
                assert!(!messages.contains("warning: "), "{messages}");
                assert_eq!(read(root, &format!(".githooks/{new}")), current);
                assert!(!root.join(".githooks").join(stale).exists());
            }
        }
    }
}

#[cfg(unix)]
mod links {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    #[test]
    fn a_link_stays_and_its_target_is_not_written() {
        for target in ["../scripts/lint.sh", "../scripts/missing.sh"] {
            let repo = repository(&[("scripts/lint.sh", SCRIPT)]);
            let root = repo.path();
            std::fs::create_dir(root.join(".githooks")).unwrap();
            symlink(target, root.join(".githooks/pre-commit")).unwrap();

            for selected in ["pre-commit", "none"] {
                let (code, messages) = init(root, selected, &[]);

                assert_eq!(code, 0, "{messages}");
                let link = std::fs::read_link(root.join(".githooks/pre-commit")).unwrap();
                assert_eq!(link.to_str(), Some(target));
                assert_eq!(read(root, "scripts/lint.sh"), SCRIPT);
                assert!(!root.join("scripts/missing.sh").exists());
                assert!(!root.join(".githooks/pre-commit.off").exists());
                assert!(
                    messages.contains("warning: .githooks/pre-commit is not a git-std shim"),
                    "{messages}"
                );
            }
        }
    }

    /// A link to a shim is a link of the user, not a file of git-std.
    #[test]
    fn a_link_to_a_shim_stays() {
        let shim = "#!/bin/bash\nexec git std hook run pre-commit -- \"$@\"\n";
        let repo = repository(&[("shared/pre-commit", shim)]);
        let root = repo.path();
        std::fs::create_dir(root.join(".githooks")).unwrap();
        symlink("../shared/pre-commit", root.join(".githooks/pre-commit")).unwrap();

        let (code, messages) = init(root, "pre-commit", &[]);

        assert_eq!(code, 0, "{messages}");
        assert!(root.join(".githooks/pre-commit").is_symlink());
        assert_eq!(read(root, "shared/pre-commit"), shim);
    }

    #[test]
    fn force_replaces_the_link_and_not_its_target() {
        for target in ["../scripts/lint.sh", "../scripts/missing.sh"] {
            let repo = repository(&[("scripts/lint.sh", SCRIPT)]);
            let root = repo.path();
            let mode = |name: &str| root.join(name).metadata().unwrap().permissions().mode();
            let mode_before = mode("scripts/lint.sh");
            std::fs::create_dir(root.join(".githooks")).unwrap();
            symlink(target, root.join(".githooks/pre-commit")).unwrap();

            let (code, messages) = init(root, "pre-commit", &["--force"]);

            assert_eq!(code, 0, "{messages}");
            assert!(!root.join(".githooks/pre-commit").is_symlink());
            assert!(read(root, ".githooks/pre-commit").contains("exec git std hook run"));
            assert_eq!(mode(".githooks/pre-commit") & 0o777, 0o755);
            assert_eq!(read(root, "scripts/lint.sh"), SCRIPT);
            assert_eq!(mode("scripts/lint.sh"), mode_before);
            assert!(!root.join("scripts/missing.sh").exists());
            assert!(
                messages.contains("warning: replaced .githooks/pre-commit, which was not"),
                "{messages}"
            );
        }
    }
}
