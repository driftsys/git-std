//! `git std init` ends with exit code 1 if a step fails, and says what is not staged
//! (#795).

mod init_support;

use std::path::Path;

use init_support::{git, init, initialized, isolated, repository, staged, write};

/// Run the commands of the message in the directory `dir`, as the user does.
fn run_printed_commands(dir: &Path, messages: &str) {
    let lines = messages.lines().map(str::trim);
    let commands: Vec<&str> = lines.filter(|line| line.starts_with("git add ")).collect();
    assert!(!commands.is_empty(), "{messages}");
    for command in commands {
        let output = isolated("sh", dir).args(["-c", command]).output().unwrap();
        assert!(output.status.success(), "{command}: {output:?}");
    }
}

#[test]
fn a_failure_to_stage_is_an_error() {
    for args in [&[][..], &["--refresh"]] {
        let repo = repository(&[("sub/file", "x\n")]);
        let root = repo.path();
        write(root, ".git/index.lock", "");

        let (code, messages) = init(root, "none", args);

        assert_eq!(code, 1, "{args:?}: {messages}");
        assert!(
            messages.contains("error: cannot stage files: "),
            "{messages}"
        );
        assert!(messages.contains("index.lock"), "{messages}");
        assert!(root.join(".git-std.toml").is_file());
        // The next run does not stage these files, so the message says how to do it.
        std::fs::remove_file(root.join(".git/index.lock")).unwrap();
        run_printed_commands(&root.join("sub"), &messages);
        git(root, &["commit", "-qnm", "chore: set up"]);
        assert_eq!(git(root, &["status", "--porcelain"]), "");
    }
}

#[test]
fn the_printed_commands_stage_changed_new_and_removed_files() {
    let repo = initialized(&[("sub/file", "x\n"), (".gitignore", "")]);
    let root = repo.path();
    // These two files are not in the index, and init writes the one that is missing.
    git(
        root,
        &[
            "rm",
            "-q",
            "--cached",
            "bootstrap",
            ".githooks/pre-push.off",
        ],
    );
    std::fs::remove_file(root.join("bootstrap")).unwrap();
    write(root, ".gitignore", ".githooks/\n");
    git(root, &["add", ".gitignore"]);
    git(root, &["commit", "-qnm", "chore: ignore the hooks"]);
    write(root, ".git/index.lock", "");

    let (code, messages) = init(root, "none", &["--force"]);

    assert_eq!(code, 1, "{messages}");
    std::fs::remove_file(root.join(".git/index.lock")).unwrap();
    run_printed_commands(&root.join("sub"), &messages);
    assert_eq!(
        git(root, &["diff", "--cached", "--no-renames", "--name-status"]),
        "D\t.githooks/pre-commit\nA\tbootstrap\n"
    );
    assert_eq!(git(root, &["diff", "--name-only"]), "");
}

/// The first command would fail if it was printed: it names a removed file, and its
/// removal is already staged.
#[test]
fn only_the_command_that_is_still_needed_is_printed() {
    let repo = initialized(&[("sub/file", "x\n")]);
    let root = repo.path();
    git(root, &["rm", "-q", "bootstrap"]);
    write(root, ".gitattributes", "bootstrap filter=broken\n");
    git(root, &["add", ".gitattributes"]);
    git(root, &["commit", "-qnm", "chore: remove a file"]);
    git(root, &["config", "filter.broken.clean", "false"]);
    git(root, &["config", "filter.broken.required", "true"]);

    let (code, messages) = init(root, "none", &[]);

    assert_eq!(code, 1, "{messages}");
    assert!(
        messages.contains("error: cannot stage files: "),
        "{messages}"
    );
    assert!(staged(root).contains(".githooks/pre-commit\n"));
    git(root, &["config", "--remove-section", "filter.broken"]);
    run_printed_commands(&root.join("sub"), &messages);
    assert_eq!(
        git(root, &["diff", "--cached", "--no-renames", "--name-status"]),
        "D\t.githooks/pre-commit\nA\t.githooks/pre-commit.off\nA\tbootstrap\n"
    );
}

/// A directory in the place of a file stops `init`, also if the tests run as root.
#[test]
fn a_later_failure_does_not_prevent_the_staging() {
    for (obstacle, action, last_staged) in [
        (".githooks/pre-commit.hooks", "write", ""),
        (
            ".githooks/pre-commit",
            "remove",
            ".githooks/post-bump.hooks\n",
        ),
        ("bootstrap", "write", ".githooks/pre-commit.off\n"),
        (".git-std.toml", "write", ".githooks/bootstrap.hooks\n"),
    ] {
        let repo = repository(&[]);
        let root = repo.path();
        std::fs::create_dir_all(root.join(obstacle)).unwrap();

        let (code, messages) = init(root, "none", &["--force"]);

        assert_eq!(code, 1, "{messages}");
        let error = format!("error: cannot {action} {obstacle}: ");
        assert!(messages.contains(&error), "{messages}");
        let staged = staged(root);
        assert!(staged.contains(last_staged), "{staged}");
        let others = git(root, &["ls-files", "--others", "--exclude-standard"]);
        assert_eq!(others, "", "{messages}");
    }
}

#[cfg(unix)]
#[test]
fn a_document_that_cannot_be_written_does_not_prevent_the_staging() {
    use std::os::unix::fs::PermissionsExt;

    let repo = repository(&[("README.md", "# A\n")]);
    let root = repo.path();
    let readme = root.join("README.md");
    std::fs::set_permissions(&readme, std::fs::Permissions::from_mode(0o444)).unwrap();
    if std::fs::File::options().append(true).open(&readme).is_ok() {
        return; // This user can write each file, as root can.
    }

    let (code, messages) = init(root, "none", &[]);

    assert_eq!(code, 1, "{messages}");
    assert!(
        messages.contains("error: cannot update README.md: "),
        "{messages}"
    );
    let staged = staged(root);
    assert!(staged.starts_with(".git-std.toml\n"), "{staged}");
    assert!(staged.ends_with("\nbootstrap\n"), "{staged}");
    let others = git(root, &["ls-files", "--others", "--exclude-standard"]);
    assert_eq!(others, "", "{messages}");
}
