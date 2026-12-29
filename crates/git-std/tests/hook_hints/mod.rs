use super::hook_script_support::std_in;

pub(super) const NO_CALL: &str = "custom script, no git-std call";

/// `git std doctor` ends with exit code 1, and the only hint contains each of `texts`.
pub(super) fn assert_hint(root: &std::path::Path, texts: &[&str]) {
    let (code, _, output) = std_in(root, &["doctor"]);
    assert_eq!(code, 1, "{output}");
    let hints: Vec<&str> = output.lines().filter(|l| l.contains("hint:")).collect();
    assert_eq!(hints.len(), 1, "{output}");
    for text in texts {
        assert!(hints[0].contains(text), "{text}: {output}");
    }
    let (code, json, _) = std_in(root, &["doctor", "--format", "json"]);
    assert_eq!(code, 1);
    assert!(json.contains("\"fail\""), "{json}");
}

pub(super) fn assert_no_hint(root: &std::path::Path) {
    let (code, _, output) = std_in(root, &["doctor"]);
    assert_eq!(code, 0, "{output}");
}
