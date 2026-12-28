//! Pattern columns in the text output of `git std hook list` (#874).

mod hook_script_support;
mod init_support;

use hook_script_support::{healthy, std_in};

fn assert_columns(commands: &str, width: usize) {
    let repo = healthy();
    init_support::write(repo.path(), ".githooks/pre-commit.hooks", commands);
    let (code, _, output) = std_in(repo.path(), &["hook", "list"]);
    assert_eq!(code, 0, "{output}");
    for pattern in ["*.rs", "*.kt"] {
        let prefix = output
            .lines()
            .find_map(|line| line.strip_suffix(pattern))
            .unwrap();
        // Four spaces indent each command.
        assert_eq!(prefix.chars().count(), 4 + width, "{prefix:?}");
    }
}

#[test]
fn hooks_list_aligns_patterns_by_character_count() {
    let long = format!("! echo café{}", "a".repeat(45));
    assert_columns(&format!("{long} *.rs\n? echo ok *.kt\n"), 56 + 4);
}

#[test]
fn longest_command_comes_second() {
    let long = "a".repeat(52);
    assert_columns(&format!("? echo ok *.kt\n! {long} *.rs\n"), 54 + 4);
}

#[test]
fn displayed_command_of_47_characters_has_four_spaces() {
    let long = "a".repeat(45);
    assert_columns(&format!("! {long} *.rs\n? echo ok *.kt\n"), 51);
}

#[test]
fn command_without_pattern_does_not_move_the_column() {
    let long = "a".repeat(70);
    assert_columns(&format!("! {long}\n! echo ok *.rs\n? echo ok *.kt\n"), 48);
}
