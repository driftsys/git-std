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

/// The section of the recipes that holds the scope rule.
fn recipes_section() -> &'static str {
    let (_, rest) = RECIPES
        .split_once("## Record a user-facing change committed as chore\n")
        .expect("recipes should hold the section about hidden changes");
    rest.split_once("\n## ")
        .map_or(rest, |(section, _)| section)
}

/// The text of the skill from the hidden change to the reason for the commit.
const SKILL_PARAGRAPH: &str = "If the dry run reports no bump-worthy commits, list the hidden \
    commits with `git log <last-tag>..HEAD --oneline` (`chore`, `build`, `ci`, ...) and decide \
    whether one changed what users receive, for example a runtime dependency update with a \
    security fix. If so, propose recording it with `git std commit --allow-empty --type fix \
    --scope <scope> -m \"<what users get>\"`, wait for approval, then re-run the dry run.";

/// The two example commits of the recipes.
const RECIPES_EXAMPLES: [&str; 2] = [
    "```bash git std commit --allow-empty --type fix --scope deps \
     -m \"update libssl to 3.4.1\" git std bump ```",
    "```bash git commit --allow-empty -m \"fix(deps): update libssl to 3.4.1\" ```",
];

/// The rule is pinned together with the text on both sides of it, so that no
/// sentence can be added next to it. Except for the examples, no other text of the
/// skill or of the section of the recipes may name `deps`.
#[test]
fn skill_and_recipes_state_the_full_deps_scope_rule() {
    for (name, text, before) in [
        ("skill", SKILL, SKILL_PARAGRAPH),
        ("recipes", recipes_section(), RECIPES_EXAMPLES[1]),
    ] {
        let mut text = flatten(text);
        let rule = format!("{before} {SCOPE_RULE} An empty commit describes");
        assert!(
            text.contains(&rule),
            "{name} should contain the full deps scope rule, with no sentence next to it"
        );
        text = text.replacen(SCOPE_RULE, "", 1);
        if name == "recipes" {
            for example in RECIPES_EXAMPLES {
                assert!(text.contains(example), "{example}");
                text = text.replacen(example, "", 1);
            }
        }
        assert!(
            !text.to_lowercase().contains("deps"),
            "{name} should not mention deps outside the scope rule"
        );
    }
}

#[test]
fn installed_skill_copies_match_the_source_skill() {
    // The generated client copies omit only the `schema: 1` frontmatter line.
    let body = SKILL
        .strip_prefix("---\nschema: 1\n")
        .expect("source skill should start with the schema line");
    let expected = format!("---\n{body}");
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
