#!/usr/bin/env python3
"""Check that the pull request title in `PR_TITLE` is a Conventional Commit.

The contract is spec section 1 of `docs/release-automation-spec.md`. The title
is only ever matched as text, never run.
"""

import os
import re
import sys

TYPES = ("feat", "fix", "perf", "refactor", "docs", "test", "ci", "build", "chore", "revert")
TITLE = re.compile(r"(?:" + "|".join(TYPES) + r")(?:\([^\sA-Z()]+\))?!?: \S.*")


def main():
    title = os.environ.get("PR_TITLE", "")
    if TITLE.fullmatch(title.strip()):
        return 0
    print(
        "Pull request title must look like type(scope)!: subject, with type one of "
        + ", ".join(TYPES)
        + "; scope is optional lowercase text without spaces, ! marks a breaking change."
    )
    return 1


if __name__ == "__main__":
    sys.exit(main())
