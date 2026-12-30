#[path = "../support/mod.rs"]
mod support;

use std::process::Command;
use support::TestRepo;

fn stops(repo: &mut TestRepo, cause: &str) {
    repo.write("VERSION", "1.2.0\n");
    repo.git(&["add", "."]);
    repo.git(&["commit", "-m", "chore: init"]);
    repo.create_tag("v1.2.0");
    repo.add_commit("fix: change");
    for args in [["--stable", "--dry-run"], ["--stable", "--yes"]] {
        let output = Command::new(TestRepo::bin_path())
            .current_dir(repo.path())
            .arg("bump")
            .args(args)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        assert_eq!(
            String::from_utf8_lossy(&output.stderr).trim(),
            format!("error: cannot update .git-std.toml: {cause}")
        );
        assert_eq!(repo.git(&["branch", "--list", "stable-v1.2"]), "");
        assert_eq!(repo.git(&["status", "--porcelain"]), "");
    }
}

#[cfg(unix)]
#[test]
fn stable_refuses_linked_config() {
    let mut repo = TestRepo::new();
    repo.write("conf/std.toml", "");
    std::os::unix::fs::symlink("conf/std.toml", repo.path().join(".git-std.toml")).unwrap();
    stops(&mut repo, "symbolic link");
}

#[test]
fn stable_refuses_ignored_config() {
    let mut repo = TestRepo::new().with_config("");
    repo.write(".gitignore", ".git-std.toml\n");
    stops(&mut repo, "Git ignores the file");
}
