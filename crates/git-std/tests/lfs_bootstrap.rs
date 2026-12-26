#[cfg(unix)]
mod unix {
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;
    use std::process::Command;

    fn repo() -> tempfile::TempDir {
        let repo = tempfile::tempdir().expect("repository");
        let status = Command::new("git")
            .arg("init")
            .current_dir(repo.path())
            .status()
            .expect("git init");
        assert!(status.success());
        // The ignore rules of the user can cover `.gitattributes`.
        let status = Command::new("git")
            .args(["config", "core.excludesFile", "/dev/null"])
            .current_dir(repo.path())
            .status()
            .expect("git config");
        assert!(status.success());
        repo
    }

    fn fake_lfs(root: &Path) -> String {
        let bin = root.join("bin");
        std::fs::create_dir_all(&bin).expect("bin");
        let executable = bin.join("git-lfs");
        std::fs::write(
            &executable,
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> \"$GIT_STD_TEST_LFS_LOG\"\nexit 0\n",
        )
        .expect("fake LFS");
        std::fs::set_permissions(executable, std::fs::Permissions::from_mode(0o755))
            .expect("executable LFS");
        format!("{}:{}", bin.display(), std::env::var("PATH").expect("PATH"))
    }

    #[test]
    fn bootstrap_uses_local_install_even_without_managed_hooks() {
        let repo = repo();
        std::fs::write(repo.path().join(".gitattributes"), "*.bin filter=lfs\n")
            .expect("attributes");
        let path = fake_lfs(repo.path());
        let log = repo.path().join("lfs.log");

        let output = assert_cmd::Command::cargo_bin("git-std")
            .expect("binary")
            .arg("bootstrap")
            .env("PATH", path)
            .env("GIT_STD_TEST_LFS_LOG", &log)
            .current_dir(repo.path())
            .output()
            .expect("bootstrap");
        assert!(output.status.success());
        assert_eq!(
            std::fs::read_to_string(log).expect("LFS commands"),
            "version\ninstall --local --skip-repo\npull\n"
        );
        assert!(!repo.path().join(".githooks").exists());
    }

    fn bootstrap_dry_run(root: &Path) -> std::process::Output {
        let path = fake_lfs(root);
        assert_cmd::Command::cargo_bin("git-std")
            .expect("binary")
            .args(["--color", "never", "bootstrap", "--dry-run"])
            .env("PATH", path)
            .env("GIT_STD_TEST_LFS_LOG", root.join("lfs.log"))
            .current_dir(root)
            .output()
            .expect("bootstrap dry-run")
    }

    /// Add `sub/.gitattributes` to the index.
    fn track_nested_attributes(root: &Path) {
        std::fs::create_dir(root.join("sub")).expect("sub");
        std::fs::write(root.join("sub/.gitattributes"), "*.txt text\n").expect("attributes");
        let status = Command::new("git")
            .args(["add", "sub/.gitattributes"])
            .current_dir(root)
            .status()
            .expect("git add");
        assert!(status.success());
    }

    #[test]
    fn attributes_that_are_not_utf8_are_read() {
        let repo = repo();
        std::fs::write(
            repo.path().join(".gitattributes"),
            b"# donn\xe9es\n*.bin filter=lfs\n",
        )
        .expect("attributes");

        let output = bootstrap_dry_run(repo.path());

        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{stderr}");
        assert!(stderr.contains("LFS objects downloaded"), "{stderr}");
    }

    #[test]
    fn a_directory_replaced_by_a_file_is_skipped() {
        let repo = repo();
        track_nested_attributes(repo.path());
        std::fs::remove_dir_all(repo.path().join("sub")).expect("remove");
        std::fs::write(repo.path().join("sub"), "file\n").expect("file");

        let output = bootstrap_dry_run(repo.path());

        assert!(output.status.success(), "{output:?}");
    }

    #[test]
    fn an_error_names_the_attributes_file() {
        let repo = repo();
        track_nested_attributes(repo.path());
        let file = repo.path().join("sub/.gitattributes");
        std::fs::remove_file(&file).expect("remove");
        // It cannot be read as a file, also when the tests run as root.
        std::fs::create_dir(&file).expect("directory");

        let output = bootstrap_dry_run(repo.path());

        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "{stderr}");
        assert!(
            stderr.contains("cannot read sub/.gitattributes"),
            "{stderr}"
        );
    }

    #[test]
    fn bootstrap_dry_run_does_not_install_or_pull_lfs() {
        let repo = repo();
        std::fs::write(repo.path().join(".gitattributes"), "*.bin filter=lfs\n")
            .expect("attributes");
        let path = fake_lfs(repo.path());
        let log = repo.path().join("lfs.log");

        let output = assert_cmd::Command::cargo_bin("git-std")
            .expect("binary")
            .args(["bootstrap", "--dry-run"])
            .env("PATH", path)
            .env("GIT_STD_TEST_LFS_LOG", &log)
            .current_dir(repo.path())
            .output()
            .expect("bootstrap dry-run");
        assert!(output.status.success());
        assert_eq!(
            std::fs::read_to_string(log).expect("LFS commands"),
            "version\n"
        );
        assert!(!repo.path().join(".githooks").exists());
        let local = Command::new("git")
            .args(["config", "--local", "--get", "filter.lfs.clean"])
            .current_dir(repo.path())
            .output()
            .expect("local config");
        assert!(!local.status.success());
    }

    #[test]
    fn deleted_tracked_attributes_do_not_block_bootstrap() {
        let repo = repo();
        let attributes = repo.path().join(".gitattributes");
        std::fs::write(&attributes, "*.bin filter=lfs\n").expect("attributes");
        let add = Command::new("git")
            .args(["add", ".gitattributes"])
            .current_dir(repo.path())
            .status()
            .expect("git add");
        assert!(add.success());
        std::fs::remove_file(attributes).expect("delete attributes");

        let output = assert_cmd::Command::cargo_bin("git-std")
            .expect("binary")
            .args(["bootstrap", "--dry-run"])
            .current_dir(repo.path())
            .output()
            .expect("bootstrap");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    fn add(root: &Path, paths: &[&str]) {
        let status = Command::new("git")
            .arg("add")
            .args(paths)
            .current_dir(root)
            .status()
            .expect("git add");
        assert!(status.success());
    }

    #[test]
    fn bootstrap_finds_lfs_rules_after_deleted_tracked_attributes() {
        let repo = repo();
        let attributes = repo.path().join(".gitattributes");
        std::fs::write(&attributes, "*.txt text\n").expect("attributes");
        std::fs::create_dir(repo.path().join("nested")).expect("nested");
        std::fs::write(
            repo.path().join("nested/.gitattributes"),
            "*.bin filter=lfs\n",
        )
        .expect("nested attributes");
        // Both files are tracked, so Git lists the deleted root file first.
        add(repo.path(), &[".gitattributes", "nested/.gitattributes"]);
        std::fs::remove_file(attributes).expect("delete attributes");
        let path = fake_lfs(repo.path());
        let log = repo.path().join("lfs.log");

        let output = assert_cmd::Command::cargo_bin("git-std")
            .expect("binary")
            .arg("bootstrap")
            .env("PATH", path)
            .env("GIT_STD_TEST_LFS_LOG", &log)
            .current_dir(repo.path())
            .output()
            .expect("bootstrap");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            std::fs::read_to_string(log).expect("LFS commands"),
            "version\ninstall --local --skip-repo\npull\n"
        );
    }

    #[test]
    fn unreadable_tracked_attributes_fail_bootstrap() {
        let repo = repo();
        let attributes = repo.path().join(".gitattributes");
        std::fs::write(&attributes, "*.bin filter=lfs\n").expect("attributes");
        add(repo.path(), &[".gitattributes"]);
        std::fs::remove_file(&attributes).expect("delete attributes");
        // A directory cannot be read as a file, also when the tests run as root.
        std::fs::create_dir(attributes).expect("attributes directory");

        let output = assert_cmd::Command::cargo_bin("git-std")
            .expect("binary")
            .args(["bootstrap", "--dry-run"])
            .current_dir(repo.path())
            .output()
            .expect("bootstrap");
        assert!(!output.status.success());
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("cannot read .gitattributes: "), "{stderr}");
    }

    #[test]
    fn bootstrap_reports_filter_install_and_pull_failures() {
        for (failing_command, expected_message) in [
            ("install", "git lfs install failed"),
            ("pull", "git lfs pull failed"),
        ] {
            let repo = repo();
            std::fs::write(repo.path().join(".gitattributes"), "*.bin filter=lfs\n")
                .expect("attributes");
            let path = fake_lfs(repo.path());
            std::fs::write(
                repo.path().join("bin/git-lfs"),
                format!("#!/bin/sh\nif [ \"$1\" = {failing_command} ]; then exit 7; fi\nexit 0\n"),
            )
            .expect("failing LFS");

            let output = assert_cmd::Command::cargo_bin("git-std")
                .expect("binary")
                .arg("bootstrap")
                .env("PATH", path)
                .current_dir(repo.path())
                .output()
                .expect("bootstrap");
            assert!(!output.status.success(), "{failing_command}");
            assert!(
                String::from_utf8_lossy(&output.stderr).contains(expected_message),
                "{failing_command}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }
}
