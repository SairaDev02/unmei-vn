#!/usr/bin/env python3
"""Run the documentation checks `check.yml`'s `actionlint` job drives.

    python3 scripts/check-docs.py structure
    python3 scripts/check-docs.py report

`structure` runs every `scripts/test-docs-*.py` suite and then
`scripts/docs.py check --checkout`. The hyphen glob is deliberate:
`test_docs_frontmatter_cases.py` holds parser fixtures, not a suite, and must
not be executed as one. `check --checkout` reads HEAD, so a clean worktree
cannot mask a stale index and the verdict does not depend on the pre-commit
hook. Where `/usr/bin/time` is executable, GNU `time -v` records the wall time
and the maximum resident set size for the provisional resource targets; where
it is absent the plain command still runs and the gate is unchanged.

`report` is the advisory complexity report and never blocks the job. It
installs the parser from the hash-pinned `docs-report-requirements.txt`, so the
install runs the reviewed builds; a failed install is tolerated and the report
then prints its one visible `report unavailable:` line. The parser is installed
in this step only, so the hook and the suites `structure` runs stay standard
library only. The parser also makes the independently established fixture
suite, `test-docs-report.py`, run here instead of skipping. Its status is kept,
not swallowed: the report still runs so the summary is produced, and the
process ends with the suite's status so a failing suite shows as a failed step
while `continue-on-error` keeps the job green. The report's own status is
deliberately dropped. When `GITHUB_STEP_SUMMARY` is set, the report appends to
it.

The repository root comes from this file's location, so the script runs from
any directory.
"""

from __future__ import annotations

import os
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SCRIPTS = ROOT / "scripts"
SUITES = "test-docs-*.py"
REPORT_SUITE = "test-docs-report.py"
DOCS = "docs.py"
REQUIREMENTS = "docs-report-requirements.txt"
GNU_TIME = "/usr/bin/time"
PIP_INSTALL = (
    "-m", "pip", "install", "--disable-pip-version-check", "--require-hashes",
    "--only-binary=:all:", "-r",
)


def suite_commands(scripts: Path) -> list[list[str]]:
    """The `test-docs-*.py` suites `structure` runs, in the order it runs them."""
    return [
        [sys.executable, str(suite)]
        for suite in sorted(scripts.glob(SUITES))
        if suite.name != REPORT_SUITE
    ]


def check_command(scripts: Path, timer: str | None) -> list[str]:
    """The committed-snapshot check, under GNU `time -v` where that timer exists."""
    command = [sys.executable, str(scripts / DOCS), "check", "--checkout"]
    return [timer, "-v", *command] if timer else command


def report_commands(scripts: Path, summary_file: str | None) -> list[list[str]]:
    """The tolerated parser install, the report's fixture suite and the report."""
    install = [sys.executable, *PIP_INSTALL, str(scripts / REQUIREMENTS)]
    suite = [sys.executable, str(scripts / REPORT_SUITE)]
    report = [sys.executable, str(scripts / DOCS), "report"]
    if summary_file:
        report += ["--summary-file", summary_file]
    return [install, suite, report]


def run(command: list[str]) -> int:
    """Run one child in the repository root and return its exit status."""
    return subprocess.run(command, cwd=ROOT, check=False).returncode


def command_structure(scripts: Path, timer: str | None, run=run) -> int:
    """Run the suites in order, then the check; a failing suite ends the step."""
    for command in suite_commands(scripts):
        status = run(command)
        if status != 0:
            return status
    return run(check_command(scripts, timer))


def command_report(scripts: Path, summary_file: str | None, run=run) -> int:
    """Run the install, the fixture suite and the report; only the suite's status counts."""
    install, suite, report = report_commands(scripts, summary_file)
    run(install)
    status = run(suite)
    run(report)
    return status


def main(argv: list[str]) -> int:
    if argv == ["structure"]:
        timer = GNU_TIME if os.access(GNU_TIME, os.X_OK) else None
        return command_structure(SCRIPTS, timer)
    if argv == ["report"]:
        return command_report(SCRIPTS, os.environ.get("GITHUB_STEP_SUMMARY"))
    sys.stderr.write("usage: check-docs.py structure|report\n")
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
