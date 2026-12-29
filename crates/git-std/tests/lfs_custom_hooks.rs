#[cfg(unix)]
mod lfs_install_support;

#[cfg(unix)]
mod unix {
    use std::os::unix::fs::PermissionsExt;

    use assert_cmd::Command;

    use super::lfs_install_support::{fake_lfs, init};

    #[test]
    fn explicit_install_refuses_to_replace_a_custom_shim() {
        let repo = tempfile::tempdir().expect("repository");
        init(repo.path());
        let shim = repo.path().join(".githooks/pre-push.off");
        std::fs::write(&shim, "#!/bin/sh\necho custom\n").expect("custom shim");
        let policy = repo.path().join(".githooks/pre-push.hooks");
        let before = std::fs::read(&policy).expect("policy");
        let path = fake_lfs(repo.path(), "#!/bin/sh\nexit 0\n");

        let output = Command::cargo_bin("git-std")
            .expect("binary")
            .args(["lfs", "install"])
            .env("PATH", path)
            .current_dir(repo.path())
            .output()
            .expect("install");
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("custom"));
        assert_eq!(std::fs::read(policy).expect("policy"), before);
        assert!(!repo.path().join(".githooks/pre-push").exists());
    }

    #[test]
    fn explicit_install_refuses_an_active_custom_shim() {
        let repo = tempfile::tempdir().expect("repository");
        init(repo.path());
        let disabled = repo.path().join(".githooks/pre-push.off");
        let active = repo.path().join(".githooks/pre-push");
        std::fs::rename(&disabled, &active).expect("activate shim");
        let custom = b"#!/bin/sh\necho custom\n";
        std::fs::write(&active, custom).expect("custom shim");
        let policy = repo.path().join(".githooks/pre-push.hooks");
        let before = std::fs::read(&policy).expect("policy");
        let path = fake_lfs(repo.path(), "#!/bin/sh\nexit 0\n");

        let output = Command::cargo_bin("git-std")
            .expect("binary")
            .args(["lfs", "install"])
            .env("PATH", path)
            .current_dir(repo.path())
            .output()
            .expect("install");
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("custom"));
        assert_eq!(std::fs::read(policy).expect("policy"), before);
        assert_eq!(std::fs::read(active).expect("shim"), custom);
    }

    /// A link is a script of the user, also if its target is a shim.
    #[test]
    fn install_refuses_a_linked_pre_push_hook() {
        for name in ["pre-push", "pre-push.off"] {
            let repo = tempfile::tempdir().expect("repository");
            init(repo.path());
            let hooks = repo.path().join(".githooks");
            let target = repo.path().join("shared");
            std::fs::rename(hooks.join("pre-push.off"), &target).expect("move the shim");
            std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o644))
                .expect("not executable");
            std::os::unix::fs::symlink("../shared", hooks.join(name)).expect("link");
            let path = fake_lfs(repo.path(), "#!/bin/sh\nexit 0\n");

            Command::cargo_bin("git-std")
                .expect("binary")
                .args(["lfs", "install"])
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("PATH", path)
                .current_dir(repo.path())
                .assert()
                .code(1)
                .stderr(predicates::str::contains("pre-push hook is custom"));

            assert!(hooks.join(name).is_symlink(), "{name}");
            let mode = target.metadata().expect("target").permissions().mode();
            assert_eq!(mode & 0o777, 0o644, "{name}");
        }
    }

    /// The disabled shim must not replace the link.
    #[test]
    fn install_refuses_a_pre_push_link_without_a_target() {
        let repo = tempfile::tempdir().expect("repository");
        init(repo.path());
        let hooks = repo.path().join(".githooks");
        std::os::unix::fs::symlink("../missing", hooks.join("pre-push")).expect("link");
        let path = fake_lfs(repo.path(), "#!/bin/sh\nexit 0\n");

        Command::cargo_bin("git-std")
            .expect("binary")
            .args(["lfs", "install"])
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("PATH", path)
            .current_dir(repo.path())
            .assert()
            .code(1)
            .stderr(predicates::str::contains("cannot read pre-push hook"));

        assert!(hooks.join("pre-push").is_symlink());
        assert!(hooks.join("pre-push.off").is_file());
    }
}
