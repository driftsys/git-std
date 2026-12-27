#[cfg(unix)]
mod unix {
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    use assert_cmd::Command;

    fn init(root: &Path) {
        let status = std::process::Command::new("git")
            .arg("init")
            .current_dir(root)
            .status()
            .expect("git init");
        assert!(status.success());
        Command::cargo_bin("git-std")
            .expect("binary")
            .arg("init")
            .env("GIT_STD_HOOKS_ENABLE", "none")
            .current_dir(root)
            .assert()
            .success();
    }

    fn fake_lfs(root: &Path, body: &str) -> String {
        let bin = root.join("bin");
        std::fs::create_dir_all(&bin).expect("bin");
        let executable = bin.join("git-lfs");
        std::fs::write(&executable, body).expect("fake LFS");
        std::fs::set_permissions(executable, std::fs::Permissions::from_mode(0o755))
            .expect("executable LFS");
        format!("{}:{}", bin.display(), std::env::var("PATH").expect("PATH"))
    }

    /// In a clone, the hooks are there, so only `bootstrap` is needed.
    #[test]
    fn install_without_hooks_path_names_bootstrap() {
        let repo = tempfile::tempdir().expect("repository");
        init(repo.path());
        let status = std::process::Command::new("git")
            .args(["config", "--unset", "core.hooksPath"])
            .current_dir(repo.path())
            .status()
            .expect("git config");
        assert!(status.success());

        Command::cargo_bin("git-std")
            .expect("binary")
            .args(["lfs", "install"])
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .current_dir(repo.path())
            .assert()
            .code(1)
            .stderr(predicates::str::contains("run 'git std bootstrap'"));
    }

    #[test]
    fn explicit_install_restores_a_commented_entry_once() {
        let repo = tempfile::tempdir().expect("repository");
        init(repo.path());
        let policy = repo.path().join(".githooks/pre-push.hooks");
        std::fs::write(
            &policy,
            "# existing\n# ! [delete] git lfs pre-push \"$@\"\n! cargo test\n",
        )
        .expect("policy");
        let path = fake_lfs(repo.path(), "#!/bin/sh\nexit 0\n");

        for _ in 0..2 {
            Command::cargo_bin("git-std")
                .expect("binary")
                .args(["lfs", "install"])
                .env("PATH", &path)
                .current_dir(repo.path())
                .assert()
                .success();
        }
        let content = std::fs::read_to_string(policy).expect("policy");
        assert_eq!(
            content
                .lines()
                .filter(|line| *line == "! [delete] git lfs pre-push \"$@\"")
                .count(),
            1
        );
        assert!(!content.contains("# ! [delete] git lfs pre-push \"$@\""));
        assert!(content.contains("! cargo test\n"));
    }

    #[test]
    fn explicit_install_restores_executable_mode_when_enabling_pre_push() {
        let repo = tempfile::tempdir().expect("repository");
        init(repo.path());
        let disabled = repo.path().join(".githooks/pre-push.off");
        std::fs::set_permissions(&disabled, std::fs::Permissions::from_mode(0o644))
            .expect("nonexecutable disabled shim");
        let path = fake_lfs(repo.path(), "#!/bin/sh\nexit 0\n");

        Command::cargo_bin("git-std")
            .expect("binary")
            .args(["lfs", "install"])
            .env("PATH", path)
            .current_dir(repo.path())
            .assert()
            .success();

        let active = repo.path().join(".githooks/pre-push");
        let mode = std::fs::metadata(active)
            .expect("active shim")
            .permissions()
            .mode();
        assert_ne!(mode & 0o111, 0, "enabled shim must be executable");
    }

    #[test]
    fn explicit_install_restores_executable_mode_on_an_active_managed_shim() {
        let repo = tempfile::tempdir().expect("repository");
        init(repo.path());
        let disabled = repo.path().join(".githooks/pre-push.off");
        let active = repo.path().join(".githooks/pre-push");
        std::fs::rename(disabled, &active).expect("activate managed shim");
        std::fs::set_permissions(&active, std::fs::Permissions::from_mode(0o644))
            .expect("nonexecutable active shim");
        let path = fake_lfs(repo.path(), "#!/bin/sh\nexit 0\n");

        Command::cargo_bin("git-std")
            .expect("binary")
            .args(["lfs", "install"])
            .env("PATH", path)
            .current_dir(repo.path())
            .assert()
            .success();

        let mode = std::fs::metadata(active)
            .expect("active shim")
            .permissions()
            .mode();
        assert_ne!(mode & 0o111, 0, "managed shim must be executable");
    }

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

    #[test]
    fn explicit_install_requires_git_lfs_before_editing_hooks() {
        let repo = tempfile::tempdir().expect("repository");
        init(repo.path());
        let policy = repo.path().join(".githooks/pre-push.hooks");
        let before = std::fs::read(&policy).expect("policy");
        // A shim that the command would repair if Git LFS were there.
        let shim = repo.path().join(".githooks/pre-push.off");
        let with_windows_line_ends = std::fs::read_to_string(&shim)
            .expect("shim")
            .replace('\n', "\r\n");
        std::fs::write(&shim, &with_windows_line_ends).expect("shim");
        let path = fake_lfs(repo.path(), "#!/bin/sh\nexit 1\n");

        let output = Command::cargo_bin("git-std")
            .expect("binary")
            .args(["lfs", "install"])
            .env("PATH", path)
            .current_dir(repo.path())
            .output()
            .expect("install");
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("git-lfs is required"));
        assert_eq!(std::fs::read(policy).expect("policy"), before);
        assert!(!repo.path().join(".githooks/pre-push").exists());
        let after = std::fs::read_to_string(&shim).expect("shim");
        assert_eq!(after, with_windows_line_ends);
    }

    #[test]
    fn failed_lfs_filter_install_preserves_hook_policy() {
        let repo = tempfile::tempdir().expect("repository");
        init(repo.path());
        let policy = repo.path().join(".githooks/pre-push.hooks");
        let before = std::fs::read(&policy).expect("policy");
        let path = fake_lfs(
            repo.path(),
            "#!/bin/sh\nif [ \"$1\" = install ]; then exit 7; fi\nexit 0\n",
        );

        let output = Command::cargo_bin("git-std")
            .expect("binary")
            .args(["lfs", "install"])
            .env("PATH", path)
            .current_dir(repo.path())
            .output()
            .expect("install");
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("git lfs install"));
        assert_eq!(std::fs::read(policy).expect("policy"), before);
        assert!(!repo.path().join(".githooks/pre-push").exists());
    }

    #[test]
    fn explicit_install_keeps_human_tool_output_off_stdout() {
        let repo = tempfile::tempdir().expect("repository");
        init(repo.path());
        let path = fake_lfs(
            repo.path(),
            "#!/bin/sh\nprintf 'LFS tool message\\n'\nexit 0\n",
        );

        let output = Command::cargo_bin("git-std")
            .expect("binary")
            .args(["lfs", "install"])
            .env("PATH", path)
            .current_dir(repo.path())
            .output()
            .expect("install");
        assert!(output.status.success());
        assert!(output.stdout.is_empty(), "stdout should remain pipeable");
        assert!(String::from_utf8_lossy(&output.stderr).contains("Git LFS configured"));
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
