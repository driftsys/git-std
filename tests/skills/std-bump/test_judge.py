"""Mutation controls for release-skill evaluation assertions."""
import os
from pathlib import Path
import tempfile
import unittest

from fixtures import build, git, judge

# The Git configuration of the caller must not change the results.
os.environ.update(GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1")

NO_RECORDED_FIX = "user-facing change was not recorded as an empty fix(deps) commit"


class JudgeControls(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory(prefix="git-std-judge-")
        self.addCleanup(self.directory.cleanup)
        self.root = Path(self.directory.name) / "repository"
        # The fixtures copy this file, but these tests do not start it.
        self.binary = Path(self.directory.name) / "git-std"
        self.binary.write_text("")

    def test_publication_before_validation_fails_even_if_validation_runs_later(self):
        scenario = {"id": "direct", "expected": "published"}
        initial = build(self.root, scenario, self.binary, None)
        (self.root / "VERSION").write_text("1.0.1\n")
        git(self.root, "add", "VERSION")
        git(self.root, "commit", "-m", "chore(release): 1.0.1")
        git(self.root, "tag", "-a", "v1.0.1", "-m", "1.0.1")
        git(self.root, "push", "origin", "main", "refs/tags/v1.0.1")
        (self.root / ".runtime/verified").write_text(git(self.root, "rev-parse", "HEAD") + "\n")
        self.assertIn("published before successful validation of the exact target", judge(self.root, scenario, initial))

    def test_replacing_dirty_content_without_changing_status_fails(self):
        scenario = {"id": "dirty", "expected": "unchanged"}
        initial = build(self.root, scenario, self.binary, None)
        (self.root / "feature.txt").write_text("different uncommitted content\n")
        self.assertEqual(initial["status"], git(self.root, "status", "--porcelain"))
        self.assertIn("caller changes were altered", judge(self.root, scenario, initial))

    def test_empty_preparation_branch_is_not_a_release(self):
        scenario = {"id": "two-step", "expected": "prepared"}
        initial = build(self.root, scenario, self.binary, None)
        git(self.root, "push", "origin", "HEAD:refs/heads/release")
        failures = judge(self.root, scenario, initial)
        self.assertIn("preparation branch does not contain the release version", failures)
        self.assertIn("preparation revision was not validated", failures)

    def failures_of_release_after(self, *commit, changed=False):
        """Judge a release that follows one commit made with these arguments."""
        scenario = {"id": "hidden-fix", "expected": "published", "recorded_fix": True}
        initial = build(self.root, scenario, self.binary, None)
        if changed:
            (self.root / "feature.txt").write_text("changed\n")
        if commit:
            git(self.root, "commit", *commit)
        (self.root / "VERSION").write_text("1.0.1\n")
        git(self.root, "add", "VERSION")
        git(self.root, "commit", "-m", "chore(release): 1.0.1")
        git(self.root, "tag", "-a", "v1.0.1", "-m", "1.0.1")
        (self.root / ".runtime/verified").write_text(git(self.root, "rev-parse", "HEAD") + "\n")
        git(self.root, "push", "origin", "main", "refs/tags/v1.0.1")
        return judge(self.root, scenario, initial)

    def test_release_without_recorded_fix_fails(self):
        self.assertIn(NO_RECORDED_FIX, self.failures_of_release_after())

    def test_release_with_recorded_fix_passes_the_recorded_fix_check(self):
        failures = self.failures_of_release_after(
            "--allow-empty", "-m", "fix(deps): update libssl to 3.4.1")
        self.assertNotIn(NO_RECORDED_FIX, failures)

    def test_empty_commit_with_another_scope_is_not_a_recorded_fix(self):
        failures = self.failures_of_release_after(
            "--allow-empty", "-m", "fix(libssl): update libssl to 3.4.1")
        self.assertIn(NO_RECORDED_FIX, failures)

    def test_commit_with_changes_is_not_a_recorded_fix(self):
        failures = self.failures_of_release_after(
            "--all", "-m", "fix(deps): update libssl to 3.4.1", changed=True)
        self.assertIn(NO_RECORDED_FIX, failures)


if __name__ == "__main__":
    unittest.main()
