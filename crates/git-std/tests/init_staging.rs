//! `git std init` stages exactly the files that it changed (#795).

mod init_support;

use std::path::Path;

use init_support::{MARKER, git, init, isolated, read, repository, write};

fn staged(root: &Path) -> String {
    git(root, &["diff", "--cached", "--name-only"])
}

/// A repository after a first `init` and a commit of its files.
fn initialized(files: &[(&str, &str)]) -> tempfile::TempDir {
    let repo = repository(files);
    let (code, messages) = init(repo.path(), "pre-commit", &[]);
    assert_eq!(code, 0, "{messages}");
    git(repo.path(), &["commit", "-qnm", "chore: set up"]);
    assert_eq!(git(repo.path(), &["status", "--porcelain"]), "");
    repo
}

fn append(root: &Path, name: &str, text: &str) {
    write(root, name, &(read(root, name) + text));
}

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
    // These two files are not in the index, and one of them is not ignored.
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

#[test]
fn tracked_files_in_an_ignored_directory_are_staged() {
    for (selected, expected) in [
        ("pre-commit", "M\t.githooks/pre-commit\n"),
        ("none", "D\t.githooks/pre-commit\n"),
    ] {
        let repo = initialized(&[]);
        let root = repo.path();
        let older = "#!/bin/bash\nexec git std hooks run pre-commit -- \"$@\"\n";
        write(root, ".githooks/pre-commit", older);
        write(root, ".gitignore", ".githooks/\n");
        git(root, &["add", "-u"]);
        git(root, &["add", ".gitignore"]);
        git(root, &["commit", "-qnm", "chore: ignore the hooks"]);

        let (code, messages) = init(root, selected, &[]);

        assert_eq!(code, 0, "{messages}");
        assert!(!messages.contains("cannot stage"), "{messages}");
        assert_eq!(
            git(root, &["diff", "--cached", "--no-renames", "--name-status"]),
            expected
        );
        // The new file of a hook that is no longer selected is ignored.
        let line = "because Git ignores it: .githooks/pre-commit.off\n";
        assert_eq!(messages.contains(line), selected == "none", "{messages}");
    }
}

/// A directory in the place of a file stops `init`, also if the tests run as root.
#[test]
fn a_later_failure_does_not_prevent_the_staging() {
    for (obstacle, expected) in [
        ("bootstrap", ".githooks/pre-commit.off\n"),
        (".git-std.toml", ".githooks/bootstrap.hooks\n"),
    ] {
        let repo = repository(&[]);
        let root = repo.path();
        std::fs::create_dir(root.join(obstacle)).unwrap();

        let (code, messages) = init(root, "none", &["--force"]);

        assert_eq!(code, 1, "{messages}");
        let error = format!("error: cannot write {obstacle}: ");
        assert!(messages.contains(&error), "{messages}");
        let staged = staged(root);
        assert!(staged.contains(expected), "{staged}");
        assert!(staged.contains(".githooks/pre-commit.hooks\n"), "{staged}");
        let others = git(root, &["ls-files", "--others", "--exclude-standard"]);
        assert_eq!(others, "", "{messages}");
    }
}

#[test]
fn edits_of_the_user_are_not_staged_on_a_second_run() {
    let repo = initialized(&[("README.md", "# A\n"), ("AGENTS.md", "# B\n")]);
    let root = repo.path();
    let edited = [
        ".git-std.toml",
        ".githooks/bootstrap.hooks",
        ".githooks/post-bump.hooks",
        ".githooks/pre-commit.hooks",
        "AGENTS.md",
        "README.md",
        "bootstrap",
    ];
    for name in edited {
        append(root, name, "# Not finished.\n");
    }
    write(root, ".githooks/notes.txt", "Not finished.\n");

    let (code, messages) = init(root, "pre-commit", &[]);

    assert_eq!(code, 0, "{messages}");
    assert_eq!(staged(root), "");
    let unstaged = git(root, &["diff", "--name-only"]);
    assert_eq!(unstaged.lines().collect::<Vec<_>>(), edited);
    assert_eq!(
        git(root, &["ls-files", "--others", "--exclude-standard"]),
        ".githooks/notes.txt\n"
    );
}

#[test]
fn a_document_is_staged_as_a_whole_if_init_changed_it() {
    let repo = repository(&[("README.md", "# A\n")]);
    let root = repo.path();
    append(root, "README.md", "An edit.\n");

    let (code, messages) = init(root, "none", &[]);

    assert_eq!(code, 0, "{messages}");
    assert!(read(root, "README.md").contains("An edit.\n"));
    assert!(staged(root).contains("README.md\n"));
    assert_eq!(git(root, &["diff", "--name-only"]), "");
}

#[test]
fn a_changed_selection_is_staged_with_the_removed_shims() {
    let repo = initialized(&[]);
    let root = repo.path();

    let (code, messages) = init(root, "pre-push", &[]);

    assert_eq!(code, 0, "{messages}");
    assert_eq!(
        git(root, &["diff", "--cached", "--no-renames", "--name-status"]),
        "D\t.githooks/pre-commit\nA\t.githooks/pre-commit.off\n\
         A\t.githooks/pre-push\nD\t.githooks/pre-push.off\n"
    );
    assert_eq!(git(root, &["diff", "--name-only"]), "");
}

/// Git does not know the removed file, so it must not be given to `git add`.
#[test]
fn a_removed_shim_that_is_not_tracked_is_no_failure() {
    let repo = repository(&[]);
    let root = repo.path();
    let shim = "#!/bin/bash\nexec git std hooks run pre-push -- \"$@\"\n";
    write(root, ".githooks/pre-push", shim);

    let (code, messages) = init(root, "none", &[]);

    assert_eq!(code, 0, "{messages}");
    assert!(!root.join(".githooks/pre-push").exists());
    assert!(staged(root).contains(".githooks/pre-push.off\n"));
}

#[test]
fn an_ignored_file_is_written_and_named_but_not_staged() {
    for args in [&[][..], &["--refresh"]] {
        let repo = repository(&[(".gitignore", ".git-std.toml\n")]);
        let root = repo.path();

        let (code, messages) = init(root, "none", args);

        assert_eq!(code, 0, "{messages}");
        assert!(root.join(".git-std.toml").is_file());
        assert!(
            messages.contains("not staged, because Git ignores it: .git-std.toml\n"),
            "{messages}"
        );
        let has_bootstrap = args.is_empty();
        assert!(!staged(root).contains(".git-std.toml"));
        assert_eq!(staged(root).contains("bootstrap\n"), has_bootstrap);
    }
}

#[test]
fn one_line_names_all_ignored_files() {
    let repo = repository(&[(".gitignore", ".githooks/\n")]);
    let root = repo.path();
    write(root, ".githooks/pre-push.off", "#!/bin/sh\nexit 0\n");

    let (code, messages) = init(root, "none", &["--force"]);

    assert_eq!(code, 0, "{messages}");
    assert_eq!(staged(root), ".git-std.toml\nbootstrap\n");
    let lines: Vec<&str> = messages.lines().filter(|l| l.contains("ignores")).collect();
    assert_eq!(lines.len(), 1, "{messages}");
    for name in ["pre-commit.hooks", "pre-push.off", "bootstrap.hooks"] {
        let name = format!(".githooks/{name}");
        assert_eq!(lines[0].matches(&name).count(), 1, "{messages}");
    }
}

/// A file system that ignores the case finds this file as `README.md`.
#[test]
fn a_document_with_another_spelling_is_unchanged() {
    let repo = repository(&[("Readme.md", "# A\n"), ("agents.md", "# B\n")]);
    let root = repo.path();

    let (code, messages) = init(root, "none", &[]);

    assert_eq!(code, 0, "{messages}");
    assert_eq!(read(root, "Readme.md"), "# A\n");
    assert_eq!(read(root, "agents.md"), "# B\n");
    git(root, &["commit", "-qnm", "chore: set up"]);
    assert_eq!(git(root, &["status", "--porcelain"]), "");
}

#[test]
fn a_document_that_is_not_utf8_gets_the_section_once() {
    let repo = repository(&[]);
    let root = repo.path();
    let latin1 = b"# Caf\xe9\n";
    std::fs::write(root.join("README.md"), latin1).unwrap();

    for _ in 0..2 {
        let (code, messages) = init(root, "none", &[]);
        assert_eq!(code, 0, "{messages}");
    }

    let content = std::fs::read(root.join("README.md")).unwrap();
    assert!(content.starts_with(latin1));
    assert_eq!(read(root, "README.md").matches(MARKER).count(), 1);
}

/// Git refuses to stage a file of a submodule from the outside.
#[test]
fn hooks_in_a_submodule_are_left_to_the_submodule() {
    let repo = repository(&[]);
    let root = repo.path();
    let hooks = root.join(".githooks");
    std::fs::create_dir(&hooks).unwrap();
    git(&hooks, &["init", "-q"]);
    let user = ["-c", "user.name=Test", "-c", "user.email=test@example.com"];
    let commit = ["commit", "-qm", "chore: start", "--allow-empty"];
    git(&hooks, &[&user[..], &commit].concat());
    git(root, &["add", ".githooks"]);
    git(root, &["commit", "-qm", "chore: add the hooks"]);

    let (code, messages) = init(root, "none", &[]);

    assert_eq!(code, 0, "{messages}");
    assert!(
        messages.contains("files in .githooks not staged, because it is another repository"),
        "{messages}"
    );
    assert_eq!(staged(root), ".git-std.toml\nbootstrap\n");
}
