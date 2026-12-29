#[cfg(unix)]
mod lfs_install_support;

#[cfg(unix)]
mod unix {
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    use assert_cmd::Command;

    use super::lfs_install_support::{fake_lfs, init};

    /// Run `git std` in `root`, and return the exit code and stderr.
    fn std_in(root: &Path, args: &[&str]) -> (Option<i32>, String) {
        std_with_lfs(root, args, "#!/bin/sh\nexit 0\n")
    }

    /// The same with the text of the script that replaces Git LFS.
    fn std_with_lfs(root: &Path, args: &[&str], lfs: &str) -> (Option<i32>, String) {
        let output = Command::cargo_bin("git-std")
            .expect("binary")
            .args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("PATH", fake_lfs(root, lfs))
            .current_dir(root)
            .output()
            .expect("git-std");
        let error = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), error)
    }

    #[test]
    fn install_accepts_a_shim_with_another_comment() {
        for name in ["pre-push", "pre-push.off"] {
            let repo = tempfile::tempdir().expect("repository");
            init(repo.path());
            let hooks = repo.path().join(".githooks");
            std::fs::rename(hooks.join("pre-push.off"), hooks.join(name)).expect("rename");
            let shim = "#!/bin/sh\n# See the wiki.\nexec git std hook run pre-push -- \"$@\"\n";
            std::fs::write(hooks.join(name), shim).expect("shim");
            std::fs::write(repo.path().join(".gitattributes"), "*.bin filter=lfs\n")
                .expect("attributes");

            let (code, error) = std_in(repo.path(), &["lfs", "install"]);

            assert_eq!(code, Some(0), "{name}: {error}");
            assert!(hooks.join("pre-push").is_file(), "{name}");
            let (_, error) = std_in(repo.path(), &["doctor"]);
            assert!(!error.contains("LFS upload"), "{name}: {error}");
        }
    }

    #[test]
    fn install_refuses_an_outdated_shim() {
        for name in ["pre-push", "pre-push.off"] {
            let repo = tempfile::tempdir().expect("repository");
            init(repo.path());
            let hooks = repo.path().join(".githooks");
            std::fs::rename(hooks.join("pre-push.off"), hooks.join(name)).expect("rename");
            let shim = "#!/bin/bash\nexec git std hooks run pre-push -- \"$@\"\n";
            std::fs::write(hooks.join(name), shim).expect("shim");
            let policy = std::fs::read(hooks.join("pre-push.hooks")).expect("policy");

            let (code, error) = std_in(repo.path(), &["lfs", "install"]);

            assert_eq!(code, Some(1), "{name}: {error}");
            assert!(error.contains("outdated"), "{name}: {error}");
            let advice = "run 'git std hook enable pre-push'";
            assert!(error.contains(advice), "{name}: {error}");
            assert_eq!(
                std::fs::read_to_string(hooks.join(name)).expect("shim"),
                shim
            );
            let after = std::fs::read(hooks.join("pre-push.hooks")).expect("policy");
            assert_eq!(after, policy, "{name}");
        }
    }

    /// A link is a script of the user, also if its target is a shim or missing.
    #[test]
    fn doctor_does_not_verify_a_linked_pre_push_hook() {
        for has_target in [true, false] {
            let repo = tempfile::tempdir().expect("repository");
            init(repo.path());
            let hooks = repo.path().join(".githooks");
            let (code, error) = std_in(repo.path(), &["lfs", "install"]);
            assert_eq!(code, Some(0), "{error}");
            let target = repo.path().join("shared");
            std::fs::rename(hooks.join("pre-push"), &target).expect("move the shim");
            std::os::unix::fs::symlink("../shared", hooks.join("pre-push")).expect("link");
            if !has_target {
                std::fs::remove_file(target).expect("remove the target");
            }
            std::fs::write(repo.path().join(".gitattributes"), "*.bin filter=lfs\n")
                .expect("attributes");

            let (_, error) = std_in(repo.path(), &["doctor"]);

            assert!(
                error.contains("LFS upload integration is unverified"),
                "{error}"
            );
        }
    }

    /// Git cannot start a file with a carriage return at the end of its `#!` line.
    #[test]
    fn install_repairs_a_shim_with_windows_line_ends() {
        for name in ["pre-push", "pre-push.off"] {
            let repo = tempfile::tempdir().expect("repository");
            init(repo.path());
            let hooks = repo.path().join(".githooks");
            let shim = "#!/bin/sh\n# Note\nexec git std hook run pre-push -- \"$@\"\n";
            std::fs::rename(hooks.join("pre-push.off"), hooks.join(name)).expect("rename");
            std::fs::write(hooks.join(name), shim.replace('\n', "\r\n")).expect("shim");

            let (code, error) = std_in(repo.path(), &["lfs", "install"]);
            assert_eq!(code, Some(0), "{name}: {error}");
            let after = std::fs::read_to_string(hooks.join("pre-push")).expect("shim");
            assert_eq!(after, shim, "{name}");

            // Replace the commands, which would start Git LFS.
            std::fs::write(hooks.join("pre-push.hooks"), "! touch \"$PWD/ran\"\n")
                .expect("commands");
            let bin = Path::new(env!("CARGO_BIN_EXE_git-std"))
                .parent()
                .expect("bin");
            let path = std::env::var("PATH").expect("PATH");
            let output = std::process::Command::new("git")
                .args(["hook", "run", "pre-push", "--", "origin", "url"])
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env_remove("GIT_STD_SKIP_HOOKS")
                .env("PATH", format!("{}:{path}", bin.display()))
                .current_dir(repo.path())
                .output()
                .expect("git hook run");
            assert!(repo.path().join("ran").exists(), "{name}: {output:?}");
        }
    }

    /// A shim that cannot be repaired stops the command before each other change.
    #[test]
    fn install_changes_nothing_if_the_repair_fails() {
        for name in ["pre-push", "pre-push.off"] {
            let repo = tempfile::tempdir().expect("repository");
            init(repo.path());
            let hooks = repo.path().join(".githooks");
            let shim = "#!/bin/sh\r\nexec git std hook run pre-push -- \"$@\"\r\n";
            std::fs::rename(hooks.join("pre-push.off"), hooks.join(name)).expect("rename");
            let path = hooks.join(name);
            std::fs::write(&path, shim).expect("shim");
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o555)).expect("mode");
            if std::fs::OpenOptions::new().write(true).open(&path).is_ok() {
                return; // This user, for example root, can write each file.
            }
            let policy = std::fs::read(hooks.join("pre-push.hooks")).expect("policy");
            let lfs = "#!/bin/sh\n[ \"$1\" = install ] && touch installed\nexit 0\n";

            let (code, error) = std_with_lfs(repo.path(), &["lfs", "install"], lfs);

            assert_eq!(code, Some(1), "{name}: {error}");
            assert!(
                error.contains("cannot repair pre-push: "),
                "{name}: {error}"
            );
            assert!(!repo.path().join("installed").exists(), "{name}");
            let after = std::fs::read(hooks.join("pre-push.hooks")).expect("policy");
            assert_eq!(after, policy, "{name}");
            assert_eq!(std::fs::read_to_string(&path).expect("shim"), shim);
        }
    }

    /// The commands of such a shim fail, so nothing is uploaded.
    #[test]
    fn doctor_does_not_count_an_outdated_shim_as_custom() {
        let repo = tempfile::tempdir().expect("repository");
        init(repo.path());
        let (code, error) = std_in(repo.path(), &["lfs", "install"]);
        assert_eq!(code, Some(0), "{error}");
        let shim = "#!/bin/bash\nexec git std hooks run pre-push -- \"$@\"\n";
        std::fs::write(repo.path().join(".githooks/pre-push"), shim).expect("shim");
        std::fs::write(repo.path().join(".gitattributes"), "*.bin filter=lfs\n")
            .expect("attributes");

        let (_, error) = std_in(repo.path(), &["doctor"]);

        assert!(error.contains("LFS uploads are not enabled"), "{error}");
        assert!(!error.contains("unverified"), "{error}");
    }
}
