//! Scaffold generation for `git std init`.
//!
//! Owns: `.git-std.toml` config and lifecycle hook templates.

use std::path::Path;

use crate::ui;

use super::{CONFIG_FILE, FileResult};

// ---------------------------------------------------------------------------
// Writers
// ---------------------------------------------------------------------------

/// Write `.git-std.toml` starter config with taplo schema directive.
///
/// When the file does not exist, or `force` is true, writes the full template.
/// Else leaves the file as it is.
pub fn write_config_file(root: &Path, force: bool) -> FileResult {
    let path = root.join(CONFIG_FILE);

    if path.exists() && !force {
        return FileResult::Skipped;
    }

    let template = generate_config_template();
    if let Err(e) = std::fs::write(&path, &template) {
        ui::error(&format!("cannot write {CONFIG_FILE}: {e}"));
        return FileResult::Error;
    }
    FileResult::Created
}

/// Whether `.git-std.toml` can be read, or does not exist. If not, report why.
pub fn is_config_readable(root: &Path) -> bool {
    match std::fs::read_to_string(root.join(CONFIG_FILE)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            ui::error(&format!("cannot read {CONFIG_FILE}: {e}"));
            false
        }
        _ => true,
    }
}

// ---------------------------------------------------------------------------
// Generated content
// ---------------------------------------------------------------------------

/// Generate the `.git-std.toml` starter config content.
fn generate_config_template() -> String {
    "\
#:schema https://driftsys.github.io/git-std/schemas/v1/git-std.schema.json

# scheme = \"semver\"          # semver | calver | patch
# strict = false             # enforce types/scopes without --strict flag
# types = [\"feat\", \"fix\", \"docs\", \"style\", \"refactor\",
#           \"perf\", \"test\", \"chore\", \"ci\", \"build\", \"revert\"]
# scopes = \"auto\"            # \"auto\" | [\"scope1\", \"scope2\"] | omit
"
    .to_string()
}

/// Generate a bump lifecycle hook template for the given hook name.
pub fn generate_lifecycle_hook_template(hook_name: &str) -> String {
    match hook_name {
        "pre-bump" => "\
# git-std hooks — pre-bump.hooks
#
# Runs after the new version is computed, before version files change.
# A non-zero exit aborts the bump. With --stable, the stable branch and its
# configuration commit already exist, and they stay.
# Use for: guard checks (clean tree, correct branch, tests pass).
#
#   !  required   abort bump on failure
#   ?  advisory   warn on failure, never abort
#
# Examples:
#   ! cargo test --workspace
#   ! git diff --exit-code   # abort if working tree is dirty
#
"
        .to_string(),
        "post-version" => "\
# git-std hooks — post-version.hooks
#
# Runs after version files are updated. $1 is the new version string (in a
# monorepo: the root version, or empty if only packages get a new version).
# Use for: building artifacts, stamping binaries, generating manifests.
#
#   !  required   abort bump on failure
#   ?  advisory   warn on failure, never abort
#
# Examples:
#   ! cargo build --release
#   ? cp target/release/mybin dist/
#
"
        .to_string(),
        "post-changelog" => "\
# git-std hooks — post-changelog.hooks
#
# Runs after CHANGELOG.md is written, before staging and commit.
# Use for: linting or reformatting the changelog.
#
#   !  required   abort bump on failure
#   ?  advisory   warn on failure, never abort
#
# Examples:
#   ? npx markdownlint-cli CHANGELOG.md
#
"
        .to_string(),
        "post-bump" => "\
# git-std hooks — post-bump.hooks
#
# Runs after the release commit, and after the tag and the push when the bump
# makes them. It also runs with --no-tag and without --push, so a command that
# publishes a release must check for the tag itself. Without --push, the tag is
# only in the local repository.
# It does not run with --no-commit or --dry-run.
# Use for: publishing, deployment, notifications.
#
#   !  required   report failure
#   ?  advisory   warn on failure, always continues
#
# The first example looks for the tag of the root version, not for the tags of
# monorepo packages. Change v if tag_prefix is not v.
#
# Examples:
#   ! if git describe --exact-match --match 'v[0-9]*' --exclude '*@*' >/dev/null 2>&1; then cargo publish; else echo 'no tag: not published'; fi
#   ? curl -X POST https://hooks.slack.com/...
#
"
        .to_string(),
        _ => format!("# git-std hooks — {hook_name}.hooks\n"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_template_has_schema_directive() {
        let t = generate_config_template();
        assert!(t.starts_with("#:schema "));
        assert!(t.contains("git-std.schema.json"));
    }

    #[test]
    fn config_template_has_commented_fields() {
        let t = generate_config_template();
        assert!(t.contains("# scheme"));
        assert!(t.contains("# strict"));
        assert!(t.contains("# types"));
        assert!(t.contains("# scopes"));
    }

    #[test]
    fn lifecycle_hook_templates_have_headers() {
        for hook in super::super::LIFECYCLE_HOOKS {
            let t = generate_lifecycle_hook_template(hook);
            assert!(
                t.contains(&format!("# git-std hooks — {hook}.hooks")),
                "{hook}.hooks template should have header"
            );
            assert!(
                t.contains("!  required"),
                "{hook}.hooks should document ! sigil"
            );
            assert!(
                t.contains("?  advisory"),
                "{hook}.hooks should document ? sigil"
            );
        }
    }

    #[test]
    fn pre_bump_template_mentions_when_it_runs() {
        let t = generate_lifecycle_hook_template("pre-bump");
        assert!(t.contains("after the new version is computed, before version files change"));
        assert!(t.contains("abort bump on failure"));
    }

    #[test]
    fn post_version_template_mentions_version_arg() {
        let t = generate_lifecycle_hook_template("post-version");
        assert!(t.contains("$1 is the new version string"));
        assert!(t.contains("empty if only packages get a new version"));
    }

    #[test]
    fn post_changelog_template_mentions_when_it_runs() {
        let t = generate_lifecycle_hook_template("post-changelog");
        assert!(t.contains("after CHANGELOG.md is written"));
    }

    #[test]
    fn post_bump_template_mentions_when_it_runs() {
        let t = generate_lifecycle_hook_template("post-bump");
        assert!(t.contains("after the release commit"));
        assert!(t.contains("must check for the tag itself"));
    }

    #[test]
    fn post_bump_example_publishes_only_with_the_tag_of_the_root() {
        let template = generate_lifecycle_hook_template("post-bump");
        let example = template
            .lines()
            .find(|line| line.starts_with("#   ! if "))
            .map(|line| line.trim_start_matches("#   ! "))
            .unwrap();
        let spec = include_str!("../../../../../docs/SPEC.md");
        assert!(spec.contains(&format!("\n!  {example}\n")), "{example}");

        let dir = tempfile::tempdir().unwrap();
        let run = |program: &str, args: &[&str]| {
            let output = std::process::Command::new(program)
                .current_dir(dir.path())
                .args(args)
                .output()
                .unwrap();
            assert!(output.status.success(), "{args:?}: {output:?}");
            String::from_utf8(output.stdout).unwrap()
        };
        run("git", &["init", "--quiet"]);
        let user = ["-c", "user.name=Test", "-c", "user.email=test@example.com"];
        let commit = ["commit", "--quiet", "--allow-empty", "-m", "release"];
        run("git", &[&user[..], &commit].concat());

        assert!(example.contains("cargo publish"), "{example}");
        let script = example.replace("cargo publish", "echo published");
        for (tag, expected) in [
            ("other@1.0.0", "no tag: not published\n"),
            ("v8@1.0.0", "no tag: not published\n"),
            ("v1.0.0", "published\n"),
        ] {
            let tag_args = ["-c", "tag.gpgSign=false", "tag", "-a", "-m", tag, tag];
            run("git", &[&user[..], &tag_args].concat());
            assert_eq!(run("sh", &["-c", &script]), expected, "{tag}");
        }
    }

    #[test]
    fn std_commit_skill_has_frontmatter() {
        let s = include_str!("../../../../../skills/std-commit/SKILL.md");
        assert!(s.starts_with("---\nschema: 1\nname: std-commit\n"));
        assert!(s.contains("git std --context"));
        assert!(s.contains("git std commit"));
    }

    #[test]
    fn std_commit_skill_includes_message_guidelines() {
        let s = include_str!("../../../../../skills/std-commit/SKILL.md");
        assert!(
            s.contains("50 characters"),
            "skill should document 50 char limit"
        );
        assert!(
            s.contains("72 characters"),
            "skill should document 72 char body wrap"
        );
        assert!(s.contains("--body"), "skill should mention --body flag");
        assert!(
            s.contains("what") && s.contains("why"),
            "skill should explain what/why guidance"
        );
    }

    #[test]
    fn std_bump_skill_has_frontmatter() {
        let s = include_str!("../../../../../skills/std-bump/SKILL.md");
        assert!(s.starts_with("---\nschema: 1\nname: std-bump\n"));
        assert!(s.contains("git std bump --dry-run"));
        assert!(s.contains("--push"));
    }
}
