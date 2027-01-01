//! Programs in place of npm and yarn, which log their arguments. `version` runs
//! `$TOOL_VERSION`. The test file also needs the module `version_file_support`.

use std::os::unix::fs::PermissionsExt;
use std::path::Path;

/// An action that writes the version `$new`, which is the argument of the program.
pub const WRITE: &str = "sed -i.bak \"s/1\\.0\\.0/$new/\" package.json; rm package.json.bak";

/// Run `git std` with programs that run `action` for the command `version`. Returns also
/// a line `<tool> <arguments>` for each call.
pub fn std_with(repo: &Path, args: &[&str], action: &str) -> (std::process::Output, String) {
    std_with_install(repo, args, action, "true")
}

/// Run with a separate action for the lock-file sync.
pub fn std_with_install(
    repo: &Path,
    args: &[&str],
    action: &str,
    install: &str,
) -> (std::process::Output, String) {
    let tools = tempfile::tempdir().unwrap();
    let log = tools.path().join("log");
    for tool in ["npm", "yarn"] {
        let file = tools.path().join(tool);
        let script = "#!/bin/sh\necho \"${0##*/} $*\" >> \"$TOOL_LOG\"\n\
            [ \"$1\" = version ] || { eval \"$TOOL_INSTALL\"; exit $?; }\n\
            arguments=\"$*\"\nnew=$2; [ \"$2\" = --new-version ] && new=$3\neval \"$TOOL_VERSION\"\n";
        std::fs::write(&file, script).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let path = std::env::var_os("PATH").unwrap();
    let paths = std::iter::once(tools.path().to_path_buf()).chain(std::env::split_paths(&path));
    let output = assert_cmd::Command::cargo_bin("git-std")
        .unwrap()
        .args(args)
        .env("PATH", std::env::join_paths(paths).unwrap())
        .env("TOOL_LOG", &log)
        .env("TOOL_VERSION", action)
        .env("TOOL_INSTALL", install)
        .envs(crate::version_file_support::NO_USER_CONFIG)
        .env("GIT_STD_NO_UPDATE_CHECK", "1")
        .current_dir(repo)
        .output()
        .unwrap();
    let calls = std::fs::read_to_string(log).unwrap_or_default();
    (output, calls)
}
