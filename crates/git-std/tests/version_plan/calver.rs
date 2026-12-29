//! A calver collision independent of the current date and commit times.
use super::version_plan::repository;

pub(super) fn collision() -> tempfile::TempDir {
    let repo = repository("calver", false, None, "fix: init");
    std::fs::write(
        repo.path().join(".git-std.toml"),
        "scheme='calver'\n[versioning]\ncalver_format='PATCH'\n",
    )
    .unwrap();
    // The most recent tag is v1. Its next counter, v2, already exists.
    for (tag, date) in [("v1", "1700000001 +0000"), ("v2", "1700000000 +0000")] {
        let status = std::process::Command::new("git")
            .current_dir(repo.path())
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_COMMITTER_DATE", date)
            .args(["tag", "-a", tag, "-m", tag])
            .status()
            .unwrap();
        assert!(status.success());
    }
    repo
}
