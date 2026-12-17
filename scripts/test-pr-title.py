#!/usr/bin/env python3
"""Tests for `scripts/pr-title.py`, the Conventional Commit title check.

Standard library only: the script runs through its own CLI with the title in
`PR_TITLE`, the way the `pr-title` workflow runs it.
"""

import os
import subprocess
import sys
import unittest
from pathlib import Path

SCRIPT = Path(__file__).with_name("pr-title.py")
TYPES = ["feat", "fix", "perf", "refactor", "docs", "test", "ci", "build", "chore", "revert"]


def run(title):
    env = {k: v for k, v in os.environ.items() if k != "PR_TITLE"}
    if title is not None:
        env["PR_TITLE"] = title
    return subprocess.run(
        [sys.executable, str(SCRIPT)], env=env, capture_output=True, text=True, check=False
    )


class TitleShape(unittest.TestCase):
    def assertValid(self, title):
        result = run(title)
        self.assertEqual(result.returncode, 0, f"{title!r}: {result.stdout}{result.stderr}")

    def assertInvalid(self, title):
        result = run(title)
        self.assertEqual(result.returncode, 1, f"{title!r} was accepted")
        lines = result.stdout.strip().splitlines()
        self.assertEqual(len(lines), 1, result.stdout)
        for kind in TYPES:
            self.assertIn(kind, lines[0])
        self.assertIn("type(scope)!: subject", lines[0])

    def test_each_allowed_type(self):
        for kind in TYPES:
            with self.subTest(kind=kind):
                self.assertValid(f"{kind}: update stuff")

    def test_optional_scope(self):
        self.assertValid("feat(ui): interface sounds")
        self.assertValid("fix(release-plz): tag name")

    def test_breaking_marker(self):
        self.assertValid("feat!: drop the old save format")
        self.assertValid("refactor(engine)!: rename the entry point")

    def test_unknown_type(self):
        self.assertInvalid("feature: add a thing")
        self.assertInvalid("Update stuff")

    def test_missing_colon_or_space(self):
        self.assertInvalid("feat add a thing")
        self.assertInvalid("feat(ui) add a thing")
        self.assertInvalid("feat:add a thing")

    def test_empty_subject(self):
        self.assertInvalid("feat:")
        self.assertInvalid("feat: ")
        self.assertInvalid("feat(ui):    ")

    def test_uppercase_type(self):
        self.assertInvalid("Feat: add a thing")
        self.assertInvalid("FIX: add a thing")

    def test_scope_with_space_or_uppercase(self):
        self.assertInvalid("feat(my scope): add a thing")
        self.assertInvalid("feat(UI): add a thing")
        self.assertInvalid("feat(): add a thing")

    def test_missing_title(self):
        self.assertInvalid(None)
        self.assertInvalid("")

    def test_shell_metacharacters_are_plain_text(self):
        marker = Path(__file__).with_name("pr-title-injected.marker")
        self.addCleanup(lambda: marker.unlink(missing_ok=True))
        self.assertValid("fix: $(rm -rf /) and `touch pr-title-injected.marker`")
        self.assertValid(f"fix: $(touch {marker}); echo \"x\" | cat > /dev/null")
        self.assertInvalid("$(rm -rf /)")
        self.assertInvalid("`id`: subject")
        self.assertFalse(marker.exists())


if __name__ == "__main__":
    unittest.main()
