//! `sh` gets the path of the message file as one word, wherever `{msg}` stands.
#![cfg(unix)]

use std::path::Path;

/// Commands that print the message, with `{msg}` in different places.
const COMMANDS: &[&str] = &[
    "cat {msg}",
    r#"cat "{msg}""#,
    "cat '{msg}'",
    r#"cat ""{msg}''"#,
    r#"test 1 = "1" && cat {msg}"#,
    r#"printf %s "it's \" " >/dev/null; cat {msg}"#,
    r#"printf %s \" it\'s >/dev/null; cat {msg}"#,
    r"printf %s '\' >/dev/null; cat {msg}",
    // A substitution has its own quotes.
    r#"echo "$(cat {msg})""#,
    r#"echo "$(cat "{msg}")""#,
    r#"echo "$(cat '{msg}')""#,
    r#"echo $(cat "{msg}")"#,
    r#"x="$(head -n1 "{msg}")" && echo "$x""#,
    r#"echo "$( (cat "{msg}") )""#,
    r#"echo "$( (true); cat "{msg}")""#,
    r#"echo "$(echo "$(cat "{msg}")")""#,
    r#"echo "$(echo ")" >/dev/null; cat {msg})""#,
    r#"echo "$(true)" >/dev/null; cat {msg}"#,
    r#"echo "$(true)$(cat {msg})""#,
    r#"echo "$((1 + 1))" >/dev/null; cat {msg}"#,
    r#"echo "\$(" >/dev/null; cat {msg}"#,
    r"echo '$(' >/dev/null; cat {msg}",
    "echo `cat {msg}`",
    "echo `cat \"{msg}\"`",
    "echo `cat '{msg}'`",
    "echo \"`cat {msg}`\"",
    "echo \"`cat \"{msg}\"`\"",
    "echo \"`cat '{msg}'`\"",
    "echo \"`true`\" >/dev/null; cat {msg}",
    "echo \"$(echo `cat \"{msg}\"`)\"",
    "echo \"`cat \\\"{msg}\\\"`\"",
    r#"cat "${2:-"{msg}"}""#,
    r#"echo "$(case x in (x) cat "{msg}";; esac)""#,
];

/// Names with characters that have a meaning in `sh`.
const NAMES: &[&str] = &[
    "plain",
    "with space",
    "a 'b' c",
    r#"a "b" c"#,
    "a $HOME c",
    r"a\$HOME\\`id`\",
    "a `id` c",
    "a $(id) c",
    r"a \ \\ \$ c",
    "a ; & | * ? < > ( ) # ~ c",
    "é 語",
];

/// Run a `commit-msg` hook with this command. Returns the exit code, and the printed text.
fn run(repo: &Path, command: &str, file: &Path, temp: Option<&Path>) -> (Option<i32>, String) {
    let hook = repo.join(".githooks/commit-msg.hooks");
    std::fs::write(hook, format!("! {command}\n")).unwrap();
    let mut program = std::process::Command::new(assert_cmd::cargo::cargo_bin("git-std"));
    program.args(["hook", "run", "commit-msg", "--"]).arg(file);
    program.env_remove("GIT_STD_SKIP_HOOKS").current_dir(repo);
    if let Some(temp) = temp {
        program.env("TMPDIR", temp);
    }
    let output = program.output().unwrap();
    let printed = String::from_utf8_lossy(&output.stdout).into_owned();
    (output.status.code(), printed)
}

fn repository() -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    let mut init = std::process::Command::new("git");
    init.args(["init", "--quiet"]).current_dir(repo.path());
    assert!(init.status().unwrap().success());
    std::fs::create_dir(repo.path().join(".githooks")).unwrap();
    repo
}

#[test]
fn each_command_reads_the_message() {
    let repo = repository();
    let temp = tempfile::tempdir().unwrap();
    for name in NAMES {
        let file = repo.path().join(name).join("COMMIT_EDITMSG");
        std::fs::create_dir(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "feat: add\n").unwrap();
        for command in COMMANDS {
            let (code, printed) = run(repo.path(), command, &file, Some(temp.path()));
            assert_eq!(code, Some(0), "{name} {command}");
            assert!(
                printed.ends_with("feat: add\n"),
                "{name} {command}: {printed}"
            );
        }
        // Git gives a relative path in the main worktree.
        let relative = file.strip_prefix(repo.path()).unwrap();
        let (code, _) = run(repo.path(), "cat {msg}", relative, Some(temp.path()));
        assert_eq!(code, Some(0), "{name}");
        // A command can also replace the file.
        let command = "sed 's/add/new/' {msg} > {msg}.new && mv {msg}.new {msg}";
        run(repo.path(), command, &file, Some(temp.path()));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "feat: new\n");
    }
    assert_eq!(std::fs::read_dir(temp.path()).unwrap().count(), 0);
}

/// Without a plain temporary directory, the command needs quotes.
#[test]
fn the_path_can_stay_as_it_is() {
    let repo = repository();
    let temp = repo.path().join("a temp");
    let file = repo.path().join("a dir/COMMIT_EDITMSG");
    std::fs::create_dir(&temp).unwrap();
    std::fs::create_dir(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "feat: add\n").unwrap();
    for (command, is_read) in [("cat \"{msg}\"", true), ("cat {msg}", false)] {
        let (code, _) = run(repo.path(), command, &file, Some(&temp));
        assert_eq!(code == Some(0), is_read, "{command}");
    }
    let (_, printed) = run(repo.path(), "echo \"{msg}\"", &file, Some(&temp));
    assert!(
        printed.ends_with(&format!("{}\n", file.display())),
        "{printed}"
    );
    assert_eq!(std::fs::read_dir(&temp).unwrap().count(), 0);
}
