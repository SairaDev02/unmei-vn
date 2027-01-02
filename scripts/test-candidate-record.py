#!/usr/bin/env python3
"""Logic tests for `scripts/candidate_record.py`.

These tests never touch the network and never read this repository's history.
Eligibility runs against a throwaway repository whose `origin` is a bare directory,
records and appendices are written into temporary directories, and the verify
kinds hash synthetic bytes.
"""

from __future__ import annotations

import copy
import hashlib
import importlib
import importlib.util
import json
import os
import re
import subprocess
import sys
import tempfile
import textwrap
import unittest
from pathlib import Path

SCRIPT = Path(__file__).with_name("candidate_record.py")

MOMENT = "2026-01-01T00:00:00Z"
CANDIDATE = "a" * 40
COORDINATOR = "b" * 40
# An export names the private source commit, which is never the public candidate.
SOURCE = "c" * 40
DIGEST_1 = "1" * 64
DIGEST_2 = "2" * 64
DIGEST_3 = "3" * 64
VERSION = "0.1.0"
PLAYER_WINDOWS = f"unmei-play-{VERSION}-x86_64-windows.zip"
PLAYER_LINUX = f"unmei-play-{VERSION}-x86_64-linux.tar.gz"
ENGINE_CRATE = f"unmei-engine-{VERSION}.crate"
MAIN_REF = "refs/heads/main"


def facts(**overrides):
    base = {
        "candidate": {"sha": CANDIDATE, "version": VERSION},
        "coordinator": {"revision": COORDINATOR, "run_id": "100", "run_attempt": 1},
        "rehearsal": False,
        "environment": {
            "toolchain": {"rust": "1.91.0", "cargo": "1.91.0"},
            "cargo_lock": {"sha256": DIGEST_1, "bytes": 4200},
            "targets": ["x86_64-pc-windows-msvc", "x86_64-unknown-linux-gnu"],
            "profile": "release",
            "runner_images": {"windows": "windows-2025", "linux": "ubuntu-24.04"},
        },
        "jobs": [{"name": "packaging-linux", "run_attempt": 1,
                  "conclusion": "success", "earlier_failures": []}],
        "hashes": [
            {"job": "packaging-windows", "name": PLAYER_WINDOWS, "kind": "archive",
             "sha256": DIGEST_1, "bytes": 100},
            {"job": "packaging-windows", "name": ENGINE_CRATE, "kind": "crate",
             "sha256": DIGEST_1, "bytes": 200},
            {"job": "packaging-windows", "name": "unmei-play.exe", "kind": "executable",
             "sha256": DIGEST_1, "bytes": 50},
            {"job": "packaging-linux", "name": PLAYER_LINUX, "kind": "archive",
             "sha256": DIGEST_2, "bytes": 100},
            {"job": "packaging-linux", "name": ENGINE_CRATE, "kind": "crate",
             "sha256": DIGEST_1, "bytes": 200},
        ],
        "artifacts": [{"name": "linux-package", "id": "77",
                       "digest": f"sha256:{DIGEST_2}", "bytes": 300}],
        "slots": {"gate": {"status": "passed", "reason": None,
                           "hashes": [{"job": "packaging-linux", "name": ENGINE_CRATE}]}},
    }
    base.update(overrides)
    return base


def set_hash(base, job, name, digest):
    base = copy.deepcopy(base)
    for entry in base["hashes"]:
        if entry["job"] == job and entry["name"] == name:
            entry["sha256"] = digest
    return base


def load_candidate_record():
    spec = importlib.util.spec_from_file_location("unmei_candidate_record_under_test", SCRIPT)
    if spec is None or spec.loader is None:  # pragma: no cover - defensive
        raise ImportError(f"cannot load {SCRIPT}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def digest_of(data):
    return hashlib.sha256(data).hexdigest()


class EligibilityTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        load_candidate_record()
        cls.lib = sys.modules["candidate_record_lib"]

    def test_a_sha_that_is_not_40_lowercase_hex_is_refused(self) -> None:
        for sha in ("abc", "A" * 40, "g" * 40, "", None, "a" * 41, "a" * 39):
            reasons = self.lib.shape_refusals(sha, MAIN_REF)
            self.assertTrue(reasons, sha)
            self.assertIn("40 lowercase hex", reasons[0])

    def test_a_dispatch_off_main_is_refused(self) -> None:
        for ref in ("refs/heads/side", "refs/pull/1/merge", "refs/tags/v0.1.0", ""):
            reasons = self.lib.shape_refusals(CANDIDATE, ref)
            self.assertEqual(len(reasons), 1)
            self.assertIn("only refs/heads/main produces a candidate", reasons[0])

    def test_a_missing_commit_is_refused(self) -> None:
        reasons = self.lib.history_refusals(CANDIDATE, False, False)
        self.assertIn("missing after a full-history fetch", reasons[0])

    def test_a_commit_outside_main_is_refused(self) -> None:
        reasons = self.lib.history_refusals(CANDIDATE, True, False)
        self.assertIn("not equal to or an ancestor of origin/main", reasons[0])

    def test_a_coordinator_revision_that_is_not_a_sha_is_refused(self) -> None:
        self.assertEqual(self.lib.revision_refusals(COORDINATOR), [])
        self.assertIn("not 40 lowercase hex", self.lib.revision_refusals("main")[0])

    def test_every_reason_is_collected_before_any_history_is_read(self) -> None:
        reasons = self.lib.eligibility_refusals("abc", "refs/heads/side")
        self.assertEqual(len(reasons), 2)
        with self.assertRaises(self.lib.Refusal) as raised:
            self.lib.require_eligible("abc", "refs/heads/side")
        self.assertIn("refs/heads/main", str(raised.exception))

    def test_the_result_keeps_the_coordinator_revision_apart(self) -> None:
        result = self.lib.eligibility_result(CANDIDATE, VERSION, COORDINATOR)
        self.assertTrue(result["eligible"])
        self.assertEqual(result["candidate_sha"], CANDIDATE)
        self.assertEqual(result["coordinator_revision"], COORDINATOR)
        self.assertEqual(result["version"], VERSION)


class EligibilityCommandTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        load_candidate_record()
        cls.scratch = tempfile.TemporaryDirectory()
        cls.root = Path(cls.scratch.name)
        cls.repo = cls.root / "repo"
        cls.repo.mkdir()
        cls.git("init", "-b", "main", cwd=cls.repo)
        cls.git("config", "user.email", "test@example.invalid", cwd=cls.repo)
        cls.git("config", "user.name", "Test", cwd=cls.repo)
        (cls.repo / "Cargo.toml").write_text(
            '[workspace.package]\nversion = "0.1.0"\n', encoding="utf-8")
        cls.git("add", "Cargo.toml", cwd=cls.repo)
        cls.git("commit", "-m", "main", cwd=cls.repo)
        cls.git("init", "--bare", str(cls.root / "origin.git"), cwd=cls.root)
        cls.git("remote", "add", "origin", str(cls.root / "origin.git"), cwd=cls.repo)
        cls.git("push", "origin", "main", cwd=cls.repo)
        cls.main_sha = cls.rev("HEAD", cwd=cls.repo)
        cls.git("checkout", "-b", "side", cwd=cls.repo)
        (cls.repo / "side.txt").write_text("side\n", encoding="utf-8")
        cls.git("add", "side.txt", cwd=cls.repo)
        cls.git("commit", "-m", "side", cwd=cls.repo)
        cls.side_sha = cls.rev("HEAD", cwd=cls.repo)
        cls.git("checkout", "main", cwd=cls.repo)

    @classmethod
    def tearDownClass(cls) -> None:
        cls.scratch.cleanup()

    @classmethod
    def git(cls, *args, cwd):
        result = subprocess.run(["git", *args], cwd=str(cwd), text=True,
                                stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        if result.returncode != 0:
            raise AssertionError(f"git {' '.join(args)}: {result.stderr}")
        return result

    @classmethod
    def rev(cls, ref, cwd):
        return cls.git("rev-parse", ref, cwd=cwd).stdout.strip()

    def run_cli(self, *args):
        return subprocess.run([sys.executable, str(SCRIPT), *args], cwd=str(self.root),
                              text=True, stdout=subprocess.PIPE,
                              stderr=subprocess.PIPE)

    def eligibility(self, sha, ref=MAIN_REF):
        return self.run_cli("eligibility", "--sha", sha, "--ref", ref,
                            "--coordinator-revision", COORDINATOR,
                            "--repo", str(self.repo))

    def test_an_ancestor_of_main_is_eligible_and_reports_the_version(self) -> None:
        out = self.root / "eligible.json"
        result = self.run_cli("eligibility", "--sha", self.main_sha, "--ref", MAIN_REF,
                              "--coordinator-revision", COORDINATOR,
                              "--repo", str(self.repo), "--json-out", str(out))
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("version: 0.1.0", result.stdout)
        self.assertIn("recorded separately, not the candidate", result.stdout)
        payload = json.loads(out.read_text(encoding="utf-8"))
        self.assertEqual(payload["candidate_sha"], self.main_sha)
        self.assertEqual(payload["coordinator_revision"], COORDINATOR)
        self.assertEqual(payload["version"], "0.1.0")

    def test_a_commit_on_a_side_branch_is_refused(self) -> None:
        result = self.eligibility(self.side_sha)
        self.assertEqual(result.returncode, 1)
        self.assertIn("not equal to or an ancestor of origin/main", result.stderr)

    def test_a_commit_that_is_not_in_the_clone_is_refused(self) -> None:
        result = self.eligibility("0" * 40)
        self.assertEqual(result.returncode, 1)
        self.assertIn("missing after a full-history fetch", result.stderr)

    def test_a_short_sha_is_refused_before_git_runs(self) -> None:
        result = self.eligibility(self.main_sha[:8])
        self.assertEqual(result.returncode, 1)
        self.assertIn("40 lowercase hex", result.stderr)

    def test_a_dispatch_from_another_ref_is_refused(self) -> None:
        result = self.eligibility(self.main_sha, ref="refs/heads/side")
        self.assertEqual(result.returncode, 1)
        self.assertIn("only refs/heads/main produces a candidate", result.stderr)


class RecordTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        load_candidate_record()
        cls.lib = sys.modules["candidate_record_lib"]
        cls.facts = sys.modules["candidate_record_facts"]

    def test_the_record_carries_every_field_and_every_slot(self) -> None:
        record = self.lib.build_record(facts(), None, MOMENT)
        self.assertEqual(record["statement"], "machine evidence only, not certified")
        self.assertEqual(record["schema"], 1)
        self.assertEqual(record["recorded_at"], MOMENT)
        self.assertFalse(record["rehearsal"])
        self.assertEqual(record["candidate"], {"sha": CANDIDATE, "version": VERSION})
        self.assertEqual(record["coordinator"],
                         {"revision": COORDINATOR, "run_id": "100", "run_attempt": 1})
        environment = record["environment"]
        self.assertEqual(environment["toolchain"]["rust"], "1.91.0")
        self.assertEqual(environment["cargo_lock"], {"sha256": DIGEST_1, "bytes": 4200})
        self.assertEqual(len(environment["targets"]), 2)
        self.assertEqual(environment["profile"], "release")
        self.assertEqual(environment["runner_images"]["linux"], "ubuntu-24.04")
        self.assertEqual(record["jobs"][0]["earlier_failures"], [])
        self.assertEqual(len(record["hashes"]), 5)
        for entry in record["hashes"]:
            self.assertIn(entry["kind"], self.facts.HASH_KINDS)
            self.assertIn(entry["name"], (PLAYER_WINDOWS, PLAYER_LINUX, ENGINE_CRATE,
                                          "unmei-play.exe"))
            self.assertGreater(entry["bytes"], 0)
        self.assertEqual(record["artifacts"][0]["digest"], f"sha256:{DIGEST_2}")
        self.assertEqual([slot["name"] for slot in record["slots"]], list(self.facts.SLOTS))
        self.assertEqual(len(record["slots"]), 14)
        self.assertIn("keiko-windows", self.facts.SLOTS)
        self.assertIn("keiko-linux", self.facts.SLOTS)
        for slot in record["slots"]:
            self.assertIn(slot["status"], self.facts.SLOT_STATUSES)
        self.assertEqual([residual["id"] for residual in record["residuals"]],
                         [key for key, _ in self.facts.RESIDUALS])
        for residual in record["residuals"]:
            self.assertEqual(residual["status"], "pending")

    def test_a_slot_the_facts_file_omits_is_not_run(self) -> None:
        record = self.lib.build_record(facts(), None, MOMENT)
        self.assertEqual(self.lib.slot_of(record, "gate")["status"], "passed")
        for name in ("coverage", "accept-linux", "human"):
            self.assertEqual(self.lib.slot_of(record, name)["status"], "not-run")

    def test_a_slot_keeps_the_hashes_it_cited(self) -> None:
        record = self.lib.build_record(facts(), None, MOMENT)
        gate = self.lib.slot_of(record, "gate")
        self.assertEqual(gate["hashes"],
                         [{"job": "packaging-linux", "name": ENGINE_CRATE}])

    def test_crate_parity_passes_when_the_two_crate_hashes_match(self) -> None:
        record = self.lib.build_record(facts(), None, MOMENT)
        self.assertEqual(self.lib.slot_of(record, "crate-parity")["status"], "passed")
        self.assertEqual(len(self.lib.slot_of(record, "crate-parity")["hashes"]), 2)

    def test_crate_parity_fails_on_a_mismatch_and_overrides_a_supplied_pass(self) -> None:
        mismatched = facts(slots={"crate-parity": {"status": "passed", "reason": None,
                                                   "hashes": []}})
        mismatched = set_hash(mismatched, "packaging-linux", ENGINE_CRATE, DIGEST_3)
        record = self.lib.build_record(mismatched, None, MOMENT)
        parity = self.lib.slot_of(record, "crate-parity")
        self.assertEqual(parity["status"], "failed")
        self.assertIn("hashes differ", parity["reason"])

    def test_crate_parity_is_not_run_when_a_packaging_job_reports_no_crate(self) -> None:
        partial = copy.deepcopy(facts())
        partial["hashes"] = [entry for entry in partial["hashes"]
                             if entry["job"] != "packaging-linux"
                             or entry["name"] != ENGINE_CRATE]
        record = self.lib.build_record(partial, None, MOMENT)
        parity = self.lib.slot_of(record, "crate-parity")
        self.assertEqual(parity["status"], "not-run")
        self.assertIn("reported no", parity["reason"])

    def test_a_rerun_that_replaced_a_hash_resets_the_slots_that_cited_it(self) -> None:
        first = self.lib.build_record(facts(), None, MOMENT)
        second_facts = facts()
        second_facts["coordinator"]["run_attempt"] = 2
        second_facts["hashes"] = [entry for entry in second_facts["hashes"]
                                  if entry["name"] != ENGINE_CRATE] + [
            {"job": "packaging-windows", "name": ENGINE_CRATE, "kind": "crate",
             "sha256": DIGEST_3, "bytes": 200},
            {"job": "packaging-linux", "name": ENGINE_CRATE, "kind": "crate",
             "sha256": DIGEST_3, "bytes": 200}]
        second_facts["slots"]["gate"] = {
            "status": "passed", "reason": None,
            "hashes": [{"job": "packaging-linux", "name": ENGINE_CRATE}]}
        second_facts["slots"]["deny"] = {
            "status": "passed", "reason": None,
            "hashes": [{"job": "packaging-linux", "name": PLAYER_LINUX}]}

        second = self.lib.build_record(second_facts, first, MOMENT)
        gate = self.lib.slot_of(second, "gate")
        self.assertEqual(gate["status"], "pending")
        self.assertIn(f"packaging-linux:{ENGINE_CRATE}", gate["reason"])
        self.assertIn("re-run replaced", gate["reason"])
        # A slot that cited bytes the re-run did not replace keeps its result.
        self.assertEqual(self.lib.slot_of(second, "deny")["status"], "passed")
        # Parity is derived from the new bytes, so it never goes pending.
        self.assertEqual(self.lib.slot_of(second, "crate-parity")["status"], "passed")

    def test_a_rerun_that_replaced_a_packaging_archive_resets_its_keiko_slot(self) -> None:
        first_facts = facts(slots={
            "keiko-windows": {"status": "passed", "reason": None,
                              "hashes": [{"job": "packaging-windows",
                                           "name": PLAYER_WINDOWS}]},
            "keiko-linux": {"status": "passed", "reason": None,
                            "hashes": [{"job": "packaging-linux",
                                         "name": PLAYER_LINUX}]},
        })
        first = self.lib.build_record(first_facts, None, MOMENT)
        self.assertEqual(self.lib.slot_of(first, "keiko-linux")["status"], "passed")
        second_facts = set_hash(first_facts, "packaging-linux", PLAYER_LINUX, DIGEST_3)
        second_facts["coordinator"]["run_attempt"] = 2

        second = self.lib.build_record(second_facts, first, MOMENT)
        keiko_linux = self.lib.slot_of(second, "keiko-linux")
        self.assertEqual(keiko_linux["status"], "pending")
        self.assertIn(f"packaging-linux:{PLAYER_LINUX}", keiko_linux["reason"])
        self.assertEqual(self.lib.slot_of(second, "keiko-windows")["status"], "passed")

    def test_an_unchanged_rerun_resets_nothing(self) -> None:
        first = self.lib.build_record(facts(), None, MOMENT)
        second_facts = facts()
        second_facts["coordinator"]["run_attempt"] = 2
        second = self.lib.build_record(second_facts, first, MOMENT)
        self.assertEqual(self.lib.slot_of(second, "gate")["status"], "passed")
        self.assertEqual(self.lib.replaced_hashes(first, {
            self.lib.hash_key(entry): entry for entry in second["hashes"]}), {})

    def test_a_rehearsal_flag_cannot_be_cleared_by_a_rerun(self) -> None:
        first = self.lib.build_record(facts(rehearsal=True), None, MOMENT)
        second_facts = facts(rehearsal=False)
        second_facts["coordinator"]["run_attempt"] = 2
        second = self.lib.build_record(second_facts, first, MOMENT)
        self.assertTrue(second["rehearsal"])
        self.assertFalse(self.lib.is_candidate_evidence(second))
        self.assertTrue(self.lib.is_candidate_evidence(first | {"rehearsal": False}))

    def test_a_new_run_id_is_not_stamped_by_an_earlier_rehearsal(self) -> None:
        first = self.lib.build_record(facts(rehearsal=True), None, MOMENT)
        second_facts = facts(rehearsal=False)
        second_facts["coordinator"]["run_id"] = "200"
        second = self.lib.build_record(second_facts, first, MOMENT)
        self.assertFalse(second["rehearsal"])
        self.assertTrue(self.lib.is_candidate_evidence(second))

    def test_a_certification_field_is_refused_wherever_it_hides(self) -> None:
        top = facts()
        top["certified"] = True
        with self.assertRaises(self.lib.Refusal) as raised:
            self.lib.build_record(top, None, MOMENT)
        self.assertIn("facts.certified", str(raised.exception))

        nested = facts()
        nested["slots"]["human"] = {"status": "passed", "reason": None, "hashes": [],
                                    "certification": "signed"}
        with self.assertRaises(self.lib.Refusal) as raised:
            self.lib.build_record(nested, None, MOMENT)
        self.assertIn("facts.slots.human.certification", str(raised.exception))

    def test_the_record_never_carries_a_certification_key(self) -> None:
        record = self.lib.build_record(facts(), None, MOMENT)
        self.assertEqual(self.facts.certification_paths(record), [])
        self.assertNotIn('"certified"', json.dumps(record))
        self.assertNotIn('"certification"', json.dumps(record))

    def test_an_unknown_slot_name_is_refused(self) -> None:
        wrong = facts(slots={"gates": {"status": "passed", "reason": None, "hashes": []}})
        with self.assertRaises(self.lib.Refusal) as raised:
            self.lib.build_record(wrong, None, MOMENT)
        self.assertIn("unknown slot(s) gates", str(raised.exception))
        self.assertIn("crate-parity", str(raised.exception))

    def test_an_unknown_status_is_refused(self) -> None:
        wrong = facts()
        wrong["slots"]["gate"] = {"status": "green", "reason": None, "hashes": []}
        with self.assertRaises(self.lib.Refusal) as raised:
            self.lib.build_record(wrong, None, MOMENT)
        self.assertIn("is not one of passed, failed, pending, not-run, inconclusive",
                      str(raised.exception))

    def test_a_residual_is_never_a_pass(self) -> None:
        for status in ("passed", "failed"):
            wrong = facts(residuals={"linux-rendered-walk": {"status": status}})
            with self.assertRaises(self.lib.Refusal) as raised:
                self.lib.build_record(wrong, None, MOMENT)
            self.assertIn("a residual is never a pass", str(raised.exception))

        inconclusive = facts(residuals={"linux-rendered-walk": {
            "status": "inconclusive", "reason": "the maintainer has no Linux GPU"}})
        record = self.lib.build_record(inconclusive, None, MOMENT)
        residual = next(item for item in record["residuals"]
                        if item["id"] == "linux-rendered-walk")
        self.assertEqual(residual["status"], "inconclusive")

    def test_an_unknown_residual_is_refused(self) -> None:
        wrong = facts(residuals={"linux-rendered-walk-2": {"status": "pending"}})
        with self.assertRaises(self.lib.Refusal) as raised:
            self.lib.build_record(wrong, None, MOMENT)
        self.assertIn("unknown residual(s)", str(raised.exception))

    def test_a_malformed_hash_is_refused(self) -> None:
        for broken in (
            {"job": "packaging-linux", "name": "x.crate", "kind": "tarball",
             "sha256": DIGEST_1, "bytes": 1},
            {"job": "packaging-linux", "name": "x.crate", "kind": "crate",
             "sha256": "ABC", "bytes": 1},
            {"job": "packaging-linux", "name": "x.crate", "kind": "crate",
             "sha256": DIGEST_1, "bytes": -1},
        ):
            wrong = copy.deepcopy(facts())
            wrong["hashes"].append(broken)
            with self.assertRaises(self.lib.Refusal):
                self.lib.build_record(wrong, None, MOMENT)

    def test_one_artifact_one_hash(self) -> None:
        wrong = copy.deepcopy(facts())
        wrong["hashes"].append({"job": "packaging-linux", "name": PLAYER_LINUX,
                                "kind": "archive", "sha256": DIGEST_3, "bytes": 100})
        with self.assertRaises(self.lib.Refusal) as raised:
            self.lib.build_record(wrong, None, MOMENT)
        self.assertIn("lists " + PLAYER_LINUX + " twice", str(raised.exception))


class RecordCommandTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        load_candidate_record()
        cls.facts = sys.modules["candidate_record_facts"]

    def setUp(self) -> None:
        self.tempdir = tempfile.TemporaryDirectory()
        self.addCleanup(self.tempdir.cleanup)
        self.root = Path(self.tempdir.name)

    def write_facts(self, payload, name="facts.json"):
        path = self.root / name
        path.write_text(json.dumps(payload), encoding="utf-8")
        return path

    def record(self, facts_path, out, *extra):
        return subprocess.run(
            [sys.executable, str(SCRIPT), "record", "--facts", str(facts_path),
             "--message", str(self.write_message()), "--out", str(out),
             "--recorded-at", MOMENT, *extra],
            cwd=str(self.root), text=True, stdout=subprocess.PIPE,
            stderr=subprocess.PIPE)

    def write_message(self, text="A commit that is not an export\n"):
        path = self.root / "candidate-message.txt"
        path.write_text(text, encoding="utf-8")
        return path

    def test_the_record_and_its_sha256_are_written_once_and_never_edited(self) -> None:
        out = self.root / "record"
        first = self.record(self.write_facts(facts()), out)
        self.assertEqual(first.returncode, 0, first.stderr)
        record_path = out / "candidate-record.json"
        sum_path = out / "candidate-record.json.sha256"
        data = record_path.read_bytes()
        digest = digest_of(data)
        self.assertIn(digest, first.stdout)
        self.assertEqual(sum_path.read_text(encoding="utf-8"),
                         f"{digest}  candidate-record.json\n")
        self.assertEqual(json.loads(data)["statement"],
                         "machine evidence only, not certified")

        second = self.record(self.write_facts(facts(), "facts2.json"), out)
        self.assertEqual(second.returncode, 1)
        self.assertIn("written once and never edited", second.stderr)
        self.assertEqual(record_path.read_bytes(), data)
        self.assertEqual(sum_path.read_text(encoding="utf-8"),
                         f"{digest}  candidate-record.json\n")

    def test_the_command_lists_every_slot_and_residual(self) -> None:
        result = self.record(self.write_facts(facts()), self.root / "record")
        self.assertEqual(result.returncode, 0, result.stderr)
        for name in self.facts.SLOTS:
            self.assertIn(name, result.stdout)
        for name, _ in self.facts.RESIDUALS:
            self.assertIn(name, result.stdout)
        self.assertIn("residuals (never a pass)", result.stdout)

    def test_the_earlier_record_resets_a_slot_through_the_command(self) -> None:
        out = self.root / "attempt1"
        self.assertEqual(self.record(self.write_facts(facts()), out).returncode, 0)
        second_facts = facts()
        second_facts["coordinator"]["run_attempt"] = 2
        second_facts["hashes"] = [
            entry for entry in second_facts["hashes"]
            if entry["name"] != ENGINE_CRATE] + [
            {"job": "packaging-windows", "name": ENGINE_CRATE, "kind": "crate",
             "sha256": DIGEST_3, "bytes": 200},
            {"job": "packaging-linux", "name": ENGINE_CRATE, "kind": "crate",
             "sha256": DIGEST_3, "bytes": 200}]
        result = self.record(self.write_facts(second_facts, "facts2.json"),
                             self.root / "attempt2",
                             "--previous", str(out / "candidate-record.json"))
        self.assertEqual(result.returncode, 0, result.stderr)
        second = json.loads((self.root / "attempt2" / "candidate-record.json")
                            .read_text(encoding="utf-8"))
        gate = next(slot for slot in second["slots"] if slot["name"] == "gate")
        self.assertEqual(gate["status"], "pending")

    def test_a_rehearsal_record_says_so_in_the_output(self) -> None:
        result = self.record(self.write_facts(facts(rehearsal=True)), self.root / "record")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("not candidate evidence", result.stdout)


class ProvenanceTests(unittest.TestCase):
    """The record copies an export's provenance lines out of the candidate's message."""

    @classmethod
    def setUpClass(cls) -> None:
        load_candidate_record()
        cls.lib = sys.modules["candidate_record_lib"]
        cls.format = sys.modules["export_provenance"]

    def setUp(self) -> None:
        self.tempdir = tempfile.TemporaryDirectory()
        self.addCleanup(self.tempdir.cleanup)
        self.root = Path(self.tempdir.name)

    def export_message(self, number=1):
        """An export commit's message, written by the format the tool ships."""
        return self.format.Record(number, VERSION, SOURCE, DIGEST_2, DIGEST_3).message()

    def record(self, message, out, name="facts.json"):
        facts_path = self.root / name
        facts_path.write_text(json.dumps(facts()), encoding="utf-8")
        message_path = self.root / (name + ".message")
        message_path.write_text(message, encoding="utf-8")
        return subprocess.run(
            [sys.executable, str(SCRIPT), "record", "--facts", str(facts_path),
             "--message", str(message_path), "--out", str(self.root / out),
             "--recorded-at", MOMENT],
            cwd=str(self.root), text=True, stdout=subprocess.PIPE,
            stderr=subprocess.PIPE)

    def written(self, out):
        path = self.root / out / "candidate-record.json"
        return json.loads(path.read_text(encoding="utf-8"))

    def test_an_export_commit_fills_the_object_with_its_four_values(self) -> None:
        result = self.record(self.export_message(), "record")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.written("record")["provenance"],
                         {"number": 1, "source": SOURCE,
                          "allowlist_digest": DIGEST_2, "manifest_digest": DIGEST_3})
        self.assertIn("export 1", result.stdout)

    def test_the_object_copies_the_number_the_message_carries(self) -> None:
        result = self.record(self.export_message(number=7), "record")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.written("record")["provenance"]["number"], 7)

    def test_any_other_commit_leaves_it_null_and_still_writes_the_record(self) -> None:
        others = {
            "rehearsal": "Rehearsal of the 0.1.0 candidate\n",
            "merge": "merge: the crate overlay and the record\n",
            "mentions": "Note that Export 1: Unmei 0.1.0 names its source\n",
            "subject-only": "Export 1: Unmei 0.1.0\n",
            "trailer": self.export_message()
                       + "Signed-off-by: Someone <someone@example.invalid>\n",
        }
        for name, message in others.items():
            with self.subTest(name):
                result = self.record(message, name, name=name + ".json")
                self.assertEqual(result.returncode, 0, result.stderr)
                record = self.written(name)
                self.assertIsNone(record["provenance"])
                self.assertEqual(record["candidate"]["sha"], CANDIDATE)
                self.assertIn("provenance: null", result.stdout)

    def test_an_export_message_with_an_unusable_value_is_refused(self) -> None:
        message = self.format.Record(1, VERSION, SOURCE, "not-a-digest",
                                     DIGEST_3).message()
        result = self.record(message, "refused")
        self.assertEqual(result.returncode, 1)
        self.assertIn("allowlist digest", result.stderr)
        self.assertFalse((self.root / "refused").exists())


class VerifyTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        load_candidate_record()
        cls.lib = sys.modules["candidate_record_lib"]
        cls.facts = sys.modules["candidate_record_facts"]
        cls.appendices = sys.modules["candidate_record_appendix"]

    def setUp(self) -> None:
        self.tempdir = tempfile.TemporaryDirectory()
        self.addCleanup(self.tempdir.cleanup)
        self.root = Path(self.tempdir.name)

    def write_record(self, crate_digest, **overrides):
        payload = set_hash(set_hash(facts(**overrides), "packaging-linux",
                                    ENGINE_CRATE, crate_digest),
                           "packaging-windows", ENGINE_CRATE, crate_digest)
        record = self.lib.build_record(payload, None, MOMENT)
        path = self.root / "candidate-record.json"
        path.write_bytes(self.lib.record_bytes(record))
        return path, record

    def write_appendix(self, record_path, record, stage="engine-publication"):
        path = self.root / f"appendix-{stage}.md"
        path.write_text(self.appendices.template(
            stage, record, self.lib.sha256_file(record_path), "Jesse", MOMENT,
            "Windows 11, RTX 3070"), encoding="utf-8")
        return path

    def verify(self, *args):
        return subprocess.run([sys.executable, str(SCRIPT), "verify", *args,
                               "--time", MOMENT],
                              cwd=str(self.root), text=True,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE)

    def test_a_matching_local_crate_verifies_and_appends_above_the_sign_off(self) -> None:
        payload = b"the staged .crate bytes"
        digest = digest_of(payload)
        record_path, record = self.write_record(digest)
        crate = self.root / ENGINE_CRATE
        crate.write_bytes(payload)
        appendix = self.write_appendix(record_path, record)

        result = self.verify("local-crate", "--record", str(record_path),
                             "--appendix", str(appendix), "--crate", str(crate),
                             "--name", "unmei-engine")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("verify local-crate: ok", result.stdout)
        text = appendix.read_text(encoding="utf-8")
        self.assertIn("### verify local-crate — ok", text)
        self.assertIn(f"expected `{digest}`", text)
        self.assertTrue(text.rstrip().endswith(self.appendices.SIGN_OFF_LINE))

    def test_a_mismatched_crate_is_refused_and_still_recorded(self) -> None:
        record_path, record = self.write_record(digest_of(b"the staged bytes"))
        crate = self.root / ENGINE_CRATE
        crate.write_bytes(b"other bytes")
        appendix = self.write_appendix(record_path, record)

        result = self.verify("local-crate", "--record", str(record_path),
                             "--appendix", str(appendix), "--crate", str(crate),
                             "--name", "unmei-engine")
        self.assertEqual(result.returncode, 1)
        self.assertIn("not the ones the record staged", result.stderr)
        text = appendix.read_text(encoding="utf-8")
        self.assertIn("### verify local-crate — mismatch", text)
        self.assertIn(f"found `{digest_of(b'other bytes')}`", text)

    def test_a_crate_under_another_name_is_a_mismatch(self) -> None:
        payload = b"crate bytes"
        record_path, record = self.write_record(digest_of(payload))
        crate = self.root / "renamed.crate"
        crate.write_bytes(payload)
        appendix = self.write_appendix(record_path, record)
        result = self.verify("local-crate", "--record", str(record_path),
                             "--appendix", str(appendix), "--crate", str(crate),
                             "--name", "unmei-engine")
        self.assertEqual(result.returncode, 1)
        self.assertIn("file name", result.stdout)

    def test_verify_refuses_a_record_without_a_linux_crate(self) -> None:
        partial = copy.deepcopy(facts())
        partial["hashes"] = [entry for entry in partial["hashes"]
                             if entry["job"] != "packaging-linux"]
        record = self.lib.build_record(partial, None, MOMENT)
        record_path = self.root / "candidate-record.json"
        record_path.write_bytes(self.lib.record_bytes(record))
        crate = self.root / ENGINE_CRATE
        crate.write_bytes(b"crate")
        appendix = self.write_appendix(record_path, record, stage="residuals")
        result = self.verify("local-crate", "--record", str(record_path),
                             "--appendix", str(appendix), "--crate", str(crate),
                             "--name", "unmei-engine")
        self.assertEqual(result.returncode, 1)
        self.assertIn("stages no packaging-linux", result.stderr)

    def test_the_sparse_index_cksum_is_checked_at_its_crate_path(self) -> None:
        digest = digest_of(b"crate")
        record_path, record = self.write_record(digest)
        index = self.root / "un" / "me" / "unmei-engine"
        index.parent.mkdir(parents=True)
        index.write_text(json.dumps({"name": "unmei-engine", "vers": VERSION,
                                     "cksum": digest}) + "\n", encoding="utf-8")
        appendix = self.write_appendix(record_path, record)

        ok = self.verify("index-cksum", "--record", str(record_path),
                         "--appendix", str(appendix), "--index-file", str(index),
                         "--name", "unmei-engine")
        self.assertEqual(ok.returncode, 0, ok.stderr)
        self.assertIn("### verify index-cksum — ok", appendix.read_text(encoding="utf-8"))

    def test_a_sparse_index_cksum_mismatch_is_refused(self) -> None:
        record_path, record = self.write_record(digest_of(b"crate"))
        index = self.root / "un" / "me" / "unmei-engine"
        index.parent.mkdir(parents=True)
        index.write_text(json.dumps({"name": "unmei-engine", "vers": VERSION,
                                     "cksum": DIGEST_3}) + "\n", encoding="utf-8")
        appendix = self.write_appendix(record_path, record)
        result = self.verify("index-cksum", "--record", str(record_path),
                             "--appendix", str(appendix), "--index-file", str(index),
                             "--name", "unmei-engine")
        self.assertEqual(result.returncode, 1)
        self.assertIn("cksum", result.stdout)

    def test_a_sparse_index_at_another_path_is_a_mismatch(self) -> None:
        digest = digest_of(b"crate")
        record_path, record = self.write_record(digest)
        index = self.root / "elsewhere" / "unmei-engine"
        index.parent.mkdir(parents=True)
        index.write_text(json.dumps({"vers": VERSION, "cksum": digest}) + "\n",
                         encoding="utf-8")
        appendix = self.write_appendix(record_path, record)
        result = self.verify("index-cksum", "--record", str(record_path),
                             "--appendix", str(appendix), "--index-file", str(index),
                             "--name", "unmei-engine")
        self.assertEqual(result.returncode, 1)
        self.assertIn("sparse-index path: expected un/me/unmei-engine", result.stdout)

    def test_a_sparse_index_without_the_version_is_refused(self) -> None:
        record_path, record = self.write_record(digest_of(b"crate"))
        index = self.root / "un" / "me" / "unmei-engine"
        index.parent.mkdir(parents=True)
        index.write_text(json.dumps({"vers": "0.0.9", "cksum": DIGEST_1}) + "\n",
                         encoding="utf-8")
        appendix = self.write_appendix(record_path, record)
        result = self.verify("index-cksum", "--record", str(record_path),
                             "--appendix", str(appendix), "--index-file", str(index),
                             "--name", "unmei-engine")
        self.assertEqual(result.returncode, 1)
        self.assertIn("lists no " + VERSION, result.stderr)

    def test_the_downloaded_crate_names_where_the_bytes_came_from(self) -> None:
        payload = b"downloaded crate bytes"
        record_path, record = self.write_record(digest_of(payload))
        crate = self.root / ENGINE_CRATE
        crate.write_bytes(payload)
        appendix = self.write_appendix(record_path, record)
        result = self.verify("download-crate", "--record", str(record_path),
                             "--appendix", str(appendix), "--crate", str(crate),
                             "--name", "unmei-engine")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("### verify download-crate — ok",
                      appendix.read_text(encoding="utf-8"))

    def test_release_assets_are_checked_against_every_sum(self) -> None:
        record_path, record = self.write_record(digest_of(b"crate"))
        downloads = self.root / "downloads"
        downloads.mkdir()
        windows = b"windows archive"
        linux = b"linux archive"
        (downloads / PLAYER_WINDOWS).write_bytes(windows)
        (downloads / PLAYER_LINUX).write_bytes(linux)
        sums = self.root / "SHA256SUMS"
        sums.write_text(f"{digest_of(windows)}  {PLAYER_WINDOWS}\n"
                        f"{digest_of(linux)}  {PLAYER_LINUX}\n", encoding="utf-8")
        payload = set_hash(set_hash(facts(), "packaging-windows", PLAYER_WINDOWS,
                                    digest_of(windows)),
                           "packaging-linux", PLAYER_LINUX, digest_of(linux))
        record = self.lib.build_record(payload, None, MOMENT)
        record_path.write_bytes(self.lib.record_bytes(record))
        appendix = self.write_appendix(record_path, record, stage="release-assets")

        result = self.verify("release-assets", "--record", str(record_path),
                             "--appendix", str(appendix), "--dir", str(downloads),
                             "--sums", str(sums))
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("### verify release-assets — ok",
                      appendix.read_text(encoding="utf-8"))

    def test_a_missing_or_wrong_release_asset_is_refused(self) -> None:
        record_path, record = self.write_record(digest_of(b"crate"))
        downloads = self.root / "downloads"
        downloads.mkdir()
        (downloads / PLAYER_WINDOWS).write_bytes(b"tampered")
        sums = self.root / "SHA256SUMS"
        sums.write_text(f"{digest_of(b'windows archive')}  {PLAYER_WINDOWS}\n"
                        f"{digest_of(b'linux archive')}  {PLAYER_LINUX}\n",
                        encoding="utf-8")
        appendix = self.write_appendix(record_path, record, stage="release-assets")
        result = self.verify("release-assets", "--record", str(record_path),
                             "--appendix", str(appendix), "--dir", str(downloads),
                             "--sums", str(sums))
        self.assertEqual(result.returncode, 1)
        self.assertIn("missing from every --dir", result.stdout)
        self.assertIn(f"download of {PLAYER_WINDOWS} in downloads", result.stdout)
        # The record's staged archives do not match this SHA256SUMS either.
        self.assertIn(f"SHA256SUMS covers {PLAYER_WINDOWS} from packaging-windows",
                      result.stdout)

    def test_a_staged_archive_missing_from_the_sums_is_a_mismatch(self) -> None:
        record_path, record = self.write_record(digest_of(b"crate"))
        downloads = self.root / "downloads"
        downloads.mkdir()
        (downloads / PLAYER_WINDOWS).write_bytes(b"windows archive")
        sums = self.root / "SHA256SUMS"
        sums.write_text(f"{digest_of(b'windows archive')}  {PLAYER_WINDOWS}\n",
                        encoding="utf-8")
        appendix = self.write_appendix(record_path, record, stage="release-assets")
        result = self.verify("release-assets", "--record", str(record_path),
                             "--appendix", str(appendix), "--dir", str(downloads),
                             "--sums", str(sums))
        self.assertEqual(result.returncode, 1)
        self.assertIn(f"SHA256SUMS covers {PLAYER_LINUX}", result.stdout)

    def test_verify_refuses_an_appendix_that_cites_another_record(self) -> None:
        payload = b"crate bytes"
        record_path, record = self.write_record(digest_of(payload))
        other = self.root / "other-record.json"
        other.write_bytes(self.lib.record_bytes(
            self.lib.build_record(facts(), None, "2026-02-02T00:00:00Z")))
        appendix = self.write_appendix(other, record, stage="engine-publication")
        crate = self.root / ENGINE_CRATE
        crate.write_bytes(payload)
        result = self.verify("local-crate", "--record", str(record_path),
                             "--appendix", str(appendix), "--crate", str(crate),
                             "--name", "unmei-engine")
        self.assertEqual(result.returncode, 1)
        self.assertIn("does not cite this record's SHA-256", result.stderr)

    def test_verify_refuses_a_file_that_is_not_an_appendix(self) -> None:
        record_path, record = self.write_record(digest_of(b"crate"))
        appendix = self.root / "notes.md"
        appendix.write_text("# Notes\n", encoding="utf-8")
        crate = self.root / ENGINE_CRATE
        crate.write_bytes(b"crate")
        result = self.verify("local-crate", "--record", str(record_path),
                             "--appendix", str(appendix), "--crate", str(crate),
                             "--name", "unmei-engine")
        self.assertEqual(result.returncode, 1)
        self.assertIn("not a candidate-record appendix", result.stderr)


class AppendixTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        load_candidate_record()
        cls.lib = sys.modules["candidate_record_lib"]
        cls.facts = sys.modules["candidate_record_facts"]
        cls.appendices = sys.modules["candidate_record_appendix"]

    def setUp(self) -> None:
        self.tempdir = tempfile.TemporaryDirectory()
        self.addCleanup(self.tempdir.cleanup)
        self.root = Path(self.tempdir.name)
        self.record = self.lib.build_record(facts(), None, MOMENT)
        self.record_path = self.root / "candidate-record.json"
        self.record_path.write_bytes(self.lib.record_bytes(self.record))
        self.digest = digest_of(self.record_path.read_bytes())

    def appendix(self, stage, out=None, *extra):
        return subprocess.run(
            [sys.executable, str(SCRIPT), "appendix", "new", stage,
             "--record", str(self.record_path),
             "--out", str(out or self.root / f"{stage}.md"),
             "--tester", "Jesse", "--environment", "Windows 11, RTX 3070",
             "--time", MOMENT, *extra],
            cwd=str(self.root), text=True, stdout=subprocess.PIPE,
            stderr=subprocess.PIPE)

    def test_every_stage_writes_a_header_that_cites_the_record(self) -> None:
        self.assertEqual(set(self.appendices.STAGES),
                         {"windows-walk", "stranger", "residuals",
                          "engine-publication", "cli-publication", "release-assets"})
        for stage in self.appendices.STAGES:
            out = self.root / f"{stage}.md"
            result = self.appendix(stage, out)
            self.assertEqual(result.returncode, 0, result.stderr)
            text = out.read_text(encoding="utf-8")
            self.assertTrue(text.startswith(f"# Appendix: {self.appendices.STAGES[stage]}"))
            for expected in (f"- Record SHA-256: `{self.digest}`",
                             f"- Candidate SHA: `{CANDIDATE}`",
                             f"- Version: `{VERSION}`",
                             "- Rehearsal: `false`",
                             "- Hashes exercised:",
                             "- Tester: Jesse",
                             f"- Time (UTC): {MOMENT}",
                             "- Environment: Windows 11, RTX 3070"):
                self.assertIn(expected, text)
            self.assertTrue(text.rstrip().endswith(self.appendices.SIGN_OFF_LINE))
            self.assertEqual(self.lib.sha256_file(self.record_path), self.digest)

    def test_each_stage_cites_the_hashes_it_exercises(self) -> None:
        engine = self.appendices.exercised_hashes("engine-publication", self.record)
        self.assertEqual([entry["name"] for entry in engine], [ENGINE_CRATE])
        self.assertEqual(engine[0]["job"], "packaging-linux")

        walk = self.appendices.exercised_hashes("windows-walk", self.record)
        self.assertEqual({entry["job"] for entry in walk}, {"packaging-windows"})
        self.assertEqual({entry["kind"] for entry in walk}, {"archive", "executable"})

        stranger = self.appendices.exercised_hashes("stranger", self.record)
        self.assertEqual({entry["kind"] for entry in stranger}, {"archive"})

        assets = self.appendices.exercised_hashes("release-assets", self.record)
        self.assertEqual({entry["name"] for entry in assets},
                         {PLAYER_WINDOWS, PLAYER_LINUX})
        self.assertEqual(len(self.appendices.exercised_hashes("residuals", self.record)),
                         len(self.record["hashes"]))

    def test_a_rehearsal_record_says_so_in_the_header(self) -> None:
        rehearsal = self.lib.build_record(facts(rehearsal=True), None, MOMENT)
        self.record_path.write_bytes(self.lib.record_bytes(rehearsal))
        result = self.appendix("windows-walk")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("- Rehearsal: `true`",
                      (self.root / "windows-walk.md").read_text(encoding="utf-8"))
        self.assertIn("not certification evidence", result.stdout)

    def test_an_appendix_is_never_overwritten(self) -> None:
        out = self.root / "windows-walk.md"
        self.assertEqual(self.appendix("windows-walk", out).returncode, 0)
        before = out.read_bytes()
        second = self.appendix("windows-walk", out)
        self.assertEqual(second.returncode, 1)
        self.assertIn("written once and never edited", second.stderr)
        self.assertEqual(out.read_bytes(), before)

    def test_a_verification_entry_sits_above_the_sign_off(self) -> None:
        text = self.appendices.template("residuals", self.record, self.digest,
                                        "Jesse", MOMENT, "Windows 11")
        entry = self.appendices.entry(
            "release-assets", MOMENT, "release assets",
            [self.lib.Check("download of x", digest_of(b"x"), digest_of(b"y"))])
        mixed = self.appendices.append_entry(text, entry)
        self.assertLess(mixed.index("### verify release-assets — mismatch"),
                        mixed.index(self.appendices.SIGN_OFF_HEADING))
        self.assertTrue(mixed.rstrip().endswith(self.appendices.SIGN_OFF_LINE))
        with self.assertRaises(self.lib.Refusal):
            self.appendices.append_entry("# Appendix: broken\n", entry)

    def test_a_slot_keeps_the_detail_its_job_recorded(self) -> None:
        # The `deny` slot carries the advisory database's revision and the
        # `coverage` slot the counts and the witness; the record has to carry
        # them, not just the verdict.
        supplied = facts(slots={"deny": {"status": "passed", "reason": None,
                                        "detail": {"advisory_database": {
                                            "revision": "d" * 40}}}})
        record = self.lib.build_record(supplied, None, "2026-11-07T00:00:00Z")
        deny = next(slot for slot in record["slots"] if slot["name"] == "deny")
        self.assertEqual(deny["detail"]["advisory_database"]["revision"], "d" * 40)

    def test_a_detail_that_is_not_an_object_is_refused(self) -> None:
        supplied = facts(slots={"deny": {"status": "passed", "reason": None,
                                        "detail": "revision ddd"}})
        with self.assertRaises(Exception) as raised:
            self.lib.build_record(supplied, None, "2026-11-07T00:00:00Z")
        self.assertIn("detail", str(raised.exception))



REPOSITORY = SCRIPT.parent.parent
RUNBOOK = REPOSITORY / "docs" / "release-runbook.md"
PUBLISH_WORKFLOW = REPOSITORY / ".github" / "workflows" / "publish.yml"
CLI_CRATE = f"unmei-{VERSION}.crate"
# The checks that read files a command downloaded. Their file names are part of
# what the script verifies, so the documented download paths must satisfy them.
DOWNLOAD_CHECKS = ("verify index-cksum", "verify download-crate", "verify release-assets")

# Stand-ins for the network and the interpreter, prepended to each documented
# block: `curl` serves a fixture file named after the URL's last part, and
# `python3 scripts/candidate_record.py` runs this checkout's script.
SHELL_STUBS = """
curl() {
  local out="" url=""
  while [ $# -gt 0 ]; do
    case "$1" in
      -o) out="$2"; shift 2 ;;
      -*) shift ;;
      *) url="$1"; shift ;;
    esac
  done
  cp "$SERVED/${url##*/}" "$out"
}
sleep() { :; }
python3() { shift; "$UNMEI_PYTHON" "$UNMEI_SCRIPT" "$@" --time "$UNMEI_TIME"; }
"""


def sh_blocks(text):
    """Every `sh` fenced block in a Markdown text, dedented, in document order."""
    blocks, current = [], None
    for line in text.splitlines():
        if current is None:
            if line.strip() == "```sh":
                current = []
        elif line.strip() == "```":
            blocks.append(textwrap.dedent("\n".join(current)))
            current = None
        else:
            current.append(line)
    return blocks


def workflow_step_run(text, step_name):
    """The `run: |` body of the named step in a workflow file, dedented."""
    lines = text.splitlines()
    start = next(i for i, line in enumerate(lines)
                 if line.strip() == f"- name: {step_name}")
    run = next(i for i in range(start + 1, len(lines))
               if lines[i].strip() == "run: |")
    indent = len(lines[run]) - len(lines[run].lstrip())
    body = []
    for line in lines[run + 1:]:
        if line.strip() and len(line) - len(line.lstrip()) <= indent:
            break
        body.append(line)
    return textwrap.dedent("\n".join(body))


def workflow_jobs(text):
    """Each job body keyed by id, without the key line, in document order."""
    lines = text.splitlines()
    start = next(i for i, line in enumerate(lines) if line.rstrip() == "jobs:")
    jobs = {}
    name = None
    body = []
    for line in lines[start + 1:]:
        stripped = line.strip()
        if stripped and not stripped.startswith("#") and not line.startswith(" "):
            break
        if (line.startswith("  ") and not line.startswith("   ")
                and stripped.endswith(":") and not stripped.startswith("#")):
            if name is not None:
                jobs[name] = "\n".join(body)
            name = stripped[:-1].strip()
            body = []
        elif name is not None:
            body.append(line)
    if name is not None:
        jobs[name] = "\n".join(body)
    return jobs


def workflow_job_condition(block):
    match = re.search(r"^    if:\s*(.+)$", block, re.M)
    return None if match is None else match.group(1).strip()


def workflow_steps(block):
    steps = []
    current = None
    item_indent = None
    for line in block.splitlines():
        stripped = line.strip()
        if not stripped or stripped.startswith("#"):
            continue
        indent = len(line) - len(line.lstrip())
        if stripped.startswith("- ") and (item_indent is None or indent == item_indent):
            item_indent = indent
            if current is not None:
                steps.append(current)
            item = stripped[2:].strip()
            current = {"name": None, "if": None, "lines": [item]}
            if item.startswith("name:"):
                current["name"] = item.split(":", 1)[1].strip()
            elif item.startswith("if:"):
                current["if"] = item.split(":", 1)[1].strip()
        elif current is not None and item_indent is not None and indent >= item_indent + 2:
            current["lines"].append(stripped)
            if indent == item_indent + 2 and stripped.startswith("name:"):
                current["name"] = stripped.split(":", 1)[1].strip()
            elif indent == item_indent + 2 and stripped.startswith("if:"):
                current["if"] = stripped.split(":", 1)[1].strip()
    if current is not None:
        steps.append(current)
    return [{"name": step["name"], "if": step["if"],
             "text": "\n".join(step["lines"])} for step in steps]


def workflow_job_steps(text, block):
    alias = re.search(r"^\s+steps:\s*\*([A-Za-z0-9_-]+)(?:\s+#.*)?\s*$", block, re.M)
    if alias is None:
        return workflow_steps(block)
    anchor = re.search(
        rf"^(\s+)steps:\s*&{re.escape(alias.group(1))}(?:\s+#.*)?\s*\n", text, re.M)
    if anchor is None:
        raise AssertionError(f"steps alias *{alias.group(1)} has no anchor")
    anchor_indent = len(anchor.group(1))
    picked = []
    for line in text[anchor.end():].splitlines():
        stripped = line.strip()
        if (stripped and not stripped.startswith("#")
                and len(line) - len(line.lstrip()) <= anchor_indent):
            break
        picked.append(line)
    return workflow_steps("\n".join(picked))


class DocumentedCommandTests(unittest.TestCase):
    """The runbook's and publish.yml's download checks, run as written.

    Each block runs in bash against fixture downloads, so a documented file name
    or `--dir` that the script rejects fails here instead of during a release.
    """

    @classmethod
    def setUpClass(cls) -> None:
        load_candidate_record()
        cls.lib = sys.modules["candidate_record_lib"]
        cls.appendices = sys.modules["candidate_record_appendix"]

    def setUp(self) -> None:
        self.tempdir = tempfile.TemporaryDirectory()
        self.addCleanup(self.tempdir.cleanup)
        self.root = Path(self.tempdir.name)
        self.served = self.root / "served"
        self.served.mkdir()
        self.files = {
            PLAYER_WINDOWS: b"windows archive",
            PLAYER_LINUX: b"linux archive",
            ENGINE_CRATE: b"engine crate",
            CLI_CRATE: b"cli crate",
        }
        payload = facts()
        for job in ("packaging-windows", "packaging-linux"):
            payload["hashes"].append({"job": job, "name": CLI_CRATE, "kind": "crate",
                                      "sha256": DIGEST_1, "bytes": 9})
        for entry in payload["hashes"]:
            if entry["name"] in self.files:
                entry["sha256"] = digest_of(self.files[entry["name"]])
        self.record = self.lib.build_record(payload, None, MOMENT)
        self.record_path = self.root / "candidate-record.json"
        self.record_path.write_bytes(self.lib.record_bytes(self.record))
        for crate, name in (("unmei-engine", ENGINE_CRATE), ("unmei", CLI_CRATE)):
            (self.served / name).write_bytes(self.files[name])
            (self.served / crate).write_text(json.dumps(
                {"name": crate, "vers": VERSION,
                 "cksum": digest_of(self.files[name])}) + "\n", encoding="utf-8")

    def write_appendix(self, stage, name):
        (self.root / name).write_text(self.appendices.template(
            stage, self.record, self.lib.sha256_file(self.record_path), "Jesse",
            MOMENT, "Windows 11"), encoding="utf-8")

    def run_block(self, block, **variables):
        environment = dict(os.environ, SERVED=self.served.as_posix(),
                           UNMEI_PYTHON=Path(sys.executable).as_posix(),
                           UNMEI_SCRIPT=SCRIPT.as_posix(), UNMEI_TIME=MOMENT,
                           VERSION=VERSION, **variables)
        result = subprocess.run(["bash", "-c", SHELL_STUBS + block],
                                cwd=str(self.root), env=environment, text=True,
                                stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        self.assertEqual(result.returncode, 0,
                         f"{block}\n--- stdout\n{result.stdout}\n--- stderr\n{result.stderr}")

    def stage_release_downloads(self, *directories):
        sums = "".join(f"{digest_of(data)}  {name}\n" for name, data in self.files.items())
        for directory in directories:
            (self.root / directory).mkdir()
            (self.root / directory / "SHA256SUMS").write_text(sums, encoding="utf-8")
            for name in (PLAYER_WINDOWS, PLAYER_LINUX):
                (self.root / directory / name).write_bytes(self.files[name])

    def test_the_runbook_download_checks_pass_in_order(self) -> None:
        blocks = [block for block in sh_blocks(RUNBOOK.read_text(encoding="utf-8"))
                  if any(check in block for check in DOWNLOAD_CHECKS)]
        for check in ("verify index-cksum", "verify download-crate"):
            for crate in ("unmei-engine", "unmei"):
                self.assertTrue(
                    any(check in block and any(
                        line.rstrip().endswith(f"--name {crate}")
                        for line in block.splitlines()) for block in blocks),
                    f"the runbook gives no `{check}` command for {crate}")
        self.write_appendix("engine-publication", "engine-publication.md")
        self.write_appendix("cli-publication", "cli-publication.md")
        self.write_appendix("release-assets", "release-assets.md")
        # § 8 downloads the draft into published/ and the public release into
        # public/; neither holds the crates, which crates.io serves.
        self.stage_release_downloads("published", "public")

        for block in blocks:
            with self.subTest(block=block.splitlines()[0]):
                self.run_block(block, RECORD_DIR=self.root.as_posix())

    def test_the_publish_workflow_download_checks_pass(self) -> None:
        block = workflow_step_run(PUBLISH_WORKFLOW.read_text(encoding="utf-8"),
                                  "Check the published cksum and the download")
        self.write_appendix("engine-publication", "appendix.md")
        self.run_block(block, CRATE="unmei-engine",
                       RECORD_DIR=self.root.as_posix() + "/")

    def test_the_publish_workflow_appendix_records_the_environment(self) -> None:
        block = workflow_step_run(PUBLISH_WORKFLOW.read_text(encoding="utf-8"),
                                  "Start the publication appendix")
        for dry_run, expected in (("true", "no environment"),
                                  ("false", "environment crates-io")):
            with self.subTest(dry_run=dry_run):
                appendix = self.root / "appendix.md"
                if appendix.exists():
                    appendix.unlink()
                self.run_block(block, RECORD_DIR=self.root.as_posix() + "/",
                               CRATE="unmei-engine", DRY_RUN=dry_run,
                               GITHUB_ACTOR="Jesse",
                               GITHUB_REPOSITORY="SairaDev02/unmei-vn",
                               GITHUB_RUN_ID="77")
                text = appendix.read_text(encoding="utf-8")
                self.assertIn(
                    f"- Environment: GitHub Actions SairaDev02/unmei-vn, "
                    f"{expected}, run 77", text)


class PublishWorkflowTests(unittest.TestCase):
    """The dry-run path has no crates-io environment or OIDC permission."""

    @classmethod
    def setUpClass(cls) -> None:
        cls.text = PUBLISH_WORKFLOW.read_text(encoding="utf-8")
        cls.jobs = workflow_jobs(cls.text)

    def job(self, dry_run):
        matches = []
        for name, block in self.jobs.items():
            condition = workflow_job_condition(block) or ""
            if "inputs.dry_run" not in condition:
                continue
            if ("!" in condition) == dry_run:
                continue
            matches.append((name, block))
        self.assertEqual(len(matches), 1, f"dry_run={dry_run}: {list(self.jobs)}")
        return matches[0]

    def test_dry_run_job_has_no_environment_or_oidc_permission(self) -> None:
        _, block = self.job(True)
        self.assertNotIn("id-token", self.text.split("jobs:", 1)[0])
        self.assertIsNone(re.search(r"(?m)^    environment:", block))
        self.assertIsNone(re.search(r"(?m)^\s+id-token:", block))

    def test_publish_job_owns_environment_and_oidc_permission(self) -> None:
        _, block = self.job(False)
        self.assertRegex(block, r"(?m)^    environment: crates-io$")
        self.assertRegex(block, r"(?m)^      id-token: write$")

    def test_both_paths_verify_before_the_token_and_upload_the_appendix(self) -> None:
        required = (
            "Refuse a dispatch from a branch other than main",
            "Download the record and the staged payload",
            "Refuse a record that is not this candidate's release record",
            "Start the publication appendix",
            "Verify the staged crate against the record",
            "Package and verify both crates without uploading",
            "Verify the bytes this run would upload",
            "Upload the publication appendix",
        )
        for dry_run in (True, False):
            with self.subTest(dry_run=dry_run):
                _, block = self.job(dry_run)
                steps = workflow_job_steps(self.text, block)
                names = [step["name"] for step in steps]
                for name in required:
                    self.assertIn(name, names)
                auth = names.index("Authenticate with crates.io")
                for name in required[:-1]:
                    self.assertLess(names.index(name), auth)
                verified = names.index("Verify the bytes this run would upload")
                uploaded = names.index("Upload the publication appendix")
                self.assertEqual(steps[uploaded]["if"], "${{ always() }}")
                for step in steps[verified + 1:uploaded]:
                    self.assertEqual(step["if"], "${{ ! inputs.dry_run }}",
                                     step["name"])

    def test_workflow_step_parser_handles_if_first_and_anchor_comments(self) -> None:
        sample = textwrap.dedent("""\
            jobs:
              publish:
                steps: &shared # shared sequence
                  - if: ${{ ! inputs.dry_run }}
                    name: Publish
                    run: echo ok
              dry-run:
                steps: *shared # reuse shared sequence
            """)
        jobs = workflow_jobs(sample)
        steps = workflow_job_steps(sample, jobs["dry-run"])
        self.assertEqual(len(steps), 1)
        self.assertEqual(steps[0]["name"], "Publish")
        self.assertEqual(steps[0]["if"], "${{ ! inputs.dry_run }}")


if __name__ == "__main__":
    unittest.main(verbosity=2)
