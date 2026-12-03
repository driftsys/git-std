//! Guards for the `std-bump` skill: its scope rule, its installed copies and the
//! `hidden-fix` evaluation scenario that exercises the rule.

const SKILL: &str = include_str!("../../../../../skills/std-bump/SKILL.md");
const CLAUDE_COPY: &str = include_str!("../../../../../.claude/skills/std-bump/SKILL.md");
const AGENTS_COPY: &str = include_str!("../../../../../.agents/skills/std-bump/SKILL.md");
const RECIPES: &str = include_str!("../../../../../docs/recipes.md");
const SCENARIOS: &str = include_str!("../../../../../tests/skills/std-bump/scenarios.json");

const SCOPE_RULE: &str = "Use `deps` as the scope. If `git std --context` lists the allowed \
    scopes and `deps` is not one of them, use the scope of the package that shipped the \
    change instead.";

/// Collapse line wraps so a rule that wraps at 80 columns compares as one line.
fn flatten(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn skill_and_recipes_state_the_full_deps_scope_rule() {
    for (name, text) in [("skill", SKILL), ("recipes", RECIPES)] {
        assert!(
            flatten(text).contains(SCOPE_RULE),
            "{name} should contain the full deps scope rule"
        );
    }
}

#[test]
fn installed_skill_copies_match_the_source_skill() {
    // The generated client copies omit only the `schema: 1` frontmatter line.
    let expected = SKILL.replacen("schema: 1\n", "", 1);
    assert_ne!(expected, SKILL, "source skill should carry a schema line");
    assert_eq!(expected, CLAUDE_COPY, ".claude copy differs");
    assert_eq!(expected, AGENTS_COPY, ".agents copy differs");
}

#[test]
fn hidden_fix_scenario_requires_a_recorded_fix() {
    let scenarios: serde_json::Value =
        serde_json::from_str(SCENARIOS).expect("scenarios.json should parse");
    let hidden_fix = scenarios
        .as_array()
        .and_then(|all| all.iter().find(|s| s["id"] == "hidden-fix"))
        .expect("scenarios.json should hold a hidden-fix scenario");
    assert_eq!(hidden_fix["recorded_fix"], serde_json::Value::Bool(true));
}
