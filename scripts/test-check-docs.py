#!/usr/bin/env python3
"""Logic tests for the docs gate driver: `check-docs.py`.

The driver's only contact with the docs tooling is the command list it builds
and the `run` seam every command goes through, so a fake `run` proves the order,
the tolerated install, the kept suite status and the stopped-on-failure loop
without installing the parser or reading a snapshot. Standard library only, no
network.
"""

from __future__ import annotations

import importlib.util
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent


def load():
    spec = importlib.util.spec_from_file_location("check_docs", HERE / "check-docs.py")
    module = importlib.util.module_from_spec(spec)
    sys.modules["check_docs"] = module
    spec.loader.exec_module(module)
    return module


DRIVER = load()


class Scripts(unittest.TestCase):
    def setUp(self) -> None:
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.scripts = Path(temp.name)
        for name in (
            "test-docs-links.py",
            "test-docs-index.py",
            "test-docs-report.py",
            "test_docs_frontmatter_cases.py",
            "docs.py",
        ):
            (self.scripts / name).write_text("", encoding="utf-8")


class SuiteCommands(Scripts):
    def test_runs_every_suite_except_the_reports_own_in_glob_order(self) -> None:
        commands = DRIVER.suite_commands(self.scripts)
        self.assertEqual(
            [Path(command[1]).name for command in commands],
            ["test-docs-index.py", "test-docs-links.py"],
        )
        self.assertTrue(all(command[0] == sys.executable for command in commands))


class CheckCommand(Scripts):
    def test_runs_the_committed_snapshot_check(self) -> None:
        self.assertEqual(
            DRIVER.check_command(self.scripts, None),
            [sys.executable, str(self.scripts / "docs.py"), "check", "--checkout"],
        )

    def test_records_time_and_memory_under_gnu_time_when_it_exists(self) -> None:
        command = DRIVER.check_command(self.scripts, "/usr/bin/time")
        self.assertEqual(command[:3], ["/usr/bin/time", "-v", sys.executable])
        self.assertEqual(Path(command[3]).name, "docs.py")
        self.assertEqual(command[4:], ["check", "--checkout"])


class ReportCommands(Scripts):
    def test_installs_the_pinned_parser_then_the_fixture_suite_then_the_report(self) -> None:
        install, suite, report = DRIVER.report_commands(self.scripts, None)
        self.assertEqual(
            install,
            [sys.executable, "-m", "pip", "install", "--disable-pip-version-check",
             "--require-hashes", "--only-binary=:all:", "-r",
             str(self.scripts / "docs-report-requirements.txt")],
        )
        self.assertEqual(suite, [sys.executable, str(self.scripts / "test-docs-report.py")])
        self.assertEqual(
            report, [sys.executable, str(self.scripts / "docs.py"), "report"]
        )

    def test_appends_the_step_summary_only_when_it_is_set(self) -> None:
        _, _, without = DRIVER.report_commands(self.scripts, "")
        _, _, with_summary = DRIVER.report_commands(self.scripts, "/tmp/summary.md")
        self.assertNotIn("--summary-file", without)
        self.assertEqual(with_summary[-2:], ["--summary-file", "/tmp/summary.md"])


class Recorder:
    def __init__(self, statuses: dict[str, int] | None = None) -> None:
        self.statuses = statuses or {}
        self.commands: list[list[str]] = []

    def __call__(self, command: list[str]) -> int:
        self.commands.append(command)
        return self.statuses.get(Path(command[1]).name, 0)


class Structure(Scripts):
    def test_runs_the_suites_then_the_check_and_returns_its_status(self) -> None:
        recorder = Recorder({"docs.py": 3})
        status = DRIVER.command_structure(self.scripts, None, recorder)
        self.assertEqual(status, 3)
        self.assertEqual(
            [Path(command[1]).name for command in recorder.commands],
            ["test-docs-index.py", "test-docs-links.py", "docs.py"],
        )

    def test_a_failing_suite_ends_the_step_before_the_check(self) -> None:
        recorder = Recorder({"test-docs-index.py": 1})
        status = DRIVER.command_structure(self.scripts, None, recorder)
        self.assertEqual(status, 1)
        self.assertEqual(
            [Path(command[1]).name for command in recorder.commands], ["test-docs-index.py"]
        )


class Report(Scripts):
    def test_runs_all_three_and_keeps_the_suite_status(self) -> None:
        recorder = Recorder({"test-docs-report.py": 1, "docs.py": 2})
        status = DRIVER.command_report(self.scripts, None, recorder)
        self.assertEqual(status, 1)
        self.assertEqual(
            [command[1] for command in recorder.commands],
            ["-m", str(self.scripts / "test-docs-report.py"), str(self.scripts / "docs.py")],
        )

    def test_a_failed_install_still_runs_the_suite_and_the_report(self) -> None:
        recorder = Recorder({"-m": 1})
        status = DRIVER.command_report(self.scripts, None, recorder)
        self.assertEqual(status, 0)
        self.assertEqual(len(recorder.commands), 3)


if __name__ == "__main__":
    unittest.main()
