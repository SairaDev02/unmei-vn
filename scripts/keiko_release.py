#!/usr/bin/env python3
"""Run the Keiko release takes over one OS's extracted player archive.

    python3 scripts/keiko_release.py run --os linux --archive-dir package \
        --source source --out-dir keiko-linux

The candidate's exact player archive is extracted to a fresh directory and
every command runs the archived executable from that directory. The demo pack
beside it and every fixture pack under `<source>/app/tests/keiko/` (a folder
holding `pack.ron`) get `--take --format json`, and the demo pack gets
`--explore --budget 10000 --format json` ([Keiko spec §14.1]).

Each command's stdio document lands in `--out-dir` as `take-<os>-<pack>.json`
or `explore-<os>.json`, and `keiko-<os>-slot.json` carries the verdict and
detail the record keeps: the archive, each command, its exit status and a
summary parsed from its document. Any non-zero exit fails the slot and names
the command; the exit status of this script is that verdict. A setup failure
still writes a failed slot, so the record never guesses from a green job.
"""

from __future__ import annotations

import argparse
import json
import subprocess
import sys
import tarfile
import zipfile
from pathlib import Path
from typing import NamedTuple

sys.path.insert(0, str(Path(__file__).resolve().parent))
import archive_accept  # noqa: E402
from linux_walk import PACK_NAME  # noqa: E402
from package_lib import BINARY_EXE, Refusal, write_json  # noqa: E402

FIXTURE_ROOT = Path("app/tests/keiko")
EXPLORE_BUDGET = 10000
COMMAND_SECONDS = 1800.0


class Run(NamedTuple):
    kind: str
    pack: str
    argv: list
    output: str
    command: list


def slot_name(os_name):
    return f"keiko-{os_name}"


def executable_name(os_name):
    return BINARY_EXE["player"] + (".exe" if os_name == "windows" else "")


def fixture_packs(source):
    """Every fixture pack under the candidate's `app/tests/keiko/`, by name."""
    root = (Path(source) / FIXTURE_ROOT).resolve()
    if not root.is_dir():
        raise Refusal(f"no fixture pack folder at {root}; the packs come from the candidate checkout")
    packs = sorted((path for path in root.iterdir()
                    if path.is_dir() and (path / "pack.ron").is_file()),
                   key=lambda path: path.name)
    if not packs:
        raise Refusal(f"{root} holds no fixture pack; a fixture pack is a folder with pack.ron")
    return packs


def plan_runs(os_name, player, demo_pack, packs):
    """The § 3.1 command set: every take first, then the demo pack's explore."""
    exe = executable_name(os_name)
    runs = []

    def add(kind, path, label, flags):
        output = (f"explore-{os_name}.json" if kind == "explore"
                  else f"take-{os_name}-{Path(label).name}.json")
        runs.append(Run(kind, label,
                        [str(player), str(path)] + flags, output,
                        [exe, label] + flags))

    take = ["--take", "--format", "json"]
    add("take", demo_pack, PACK_NAME, take)
    for pack in packs:
        add("take", pack, (FIXTURE_ROOT / pack.name).as_posix(), take)
    add("explore", demo_pack, PACK_NAME,
        ["--explore", "--budget", str(EXPLORE_BUDGET), "--format", "json"])
    return runs


def summarize(kind, text):
    """What the record keeps of one command's JSON document."""
    try:
        document = json.loads(text)
    except json.JSONDecodeError:
        return None
    if not isinstance(document, dict):
        return None
    if kind == "take":
        takes = document.get("takes")
        if not isinstance(takes, list):
            return None
        passed = sum(1 for take in takes
                     if isinstance(take, dict) and take.get("result") == "pass")
        return {"takes": len(takes), "passed": passed, "failed": len(takes) - passed}
    findings = document.get("findings")
    if not isinstance(findings, list):
        return None
    summary = {"findings": len(findings)}
    if isinstance(document.get("budget"), dict):
        summary["budget"] = document["budget"]
    return summary


def write_slot(out, os_name, status, reason, archive=None, runs=()):
    write_json(Path(out) / f"{slot_name(os_name)}-slot.json",
               {"slot": slot_name(os_name), "status": status, "reason": reason,
                "os": os_name, "archive": archive, "runs": list(runs)})


def run_release(runner, os_name, archive_dir, source, out_dir):
    """Run one OS's takes over its extracted archive and write the slot."""
    out = Path(out_dir)
    out.mkdir(parents=True, exist_ok=True)
    archive = archive_accept.find_archive(Path(archive_dir), "player", os_name)
    packs = fixture_packs(source)
    entries = []
    failures = []
    with runner.temp_dir() as scratch_name:
        scratch = Path(scratch_name)
        root = runner.extract(archive, scratch / "player")
        player = root / executable_name(os_name)
        if not player.is_file():
            raise Refusal(f"{archive.name} carries no {player.name}")
        demo_pack = root / PACK_NAME
        if not (demo_pack / "pack.ron").is_file():
            raise Refusal(f"{archive.name} carries no {PACK_NAME}/pack.ron")
        home = scratch / "home"
        home.mkdir()
        env = archive_accept.clean_env(home)
        for run in plan_runs(os_name, player, demo_pack, packs):
            try:
                result = runner.run(run.argv, root, env, COMMAND_SECONDS)
            except subprocess.TimeoutExpired:
                failure = (f"the {run.pack} {run.kind} did not finish within "
                           f"{int(COMMAND_SECONDS)}s")
                failures.append(failure)
                print(f"{slot_name(os_name)}: {failure}", file=sys.stderr)
                break
            text = result.stdout or ""
            (out / run.output).write_bytes(text.encode("utf-8"))
            entry = {"kind": run.kind, "pack": run.pack, "command": run.command,
                     "output": run.output, "exit": result.returncode}
            summary = summarize(run.kind, text)
            if summary is not None:
                entry["summary"] = summary
            entries.append(entry)
            if result.returncode != 0:
                failure = f"the {run.pack} {run.kind} exited {result.returncode}"
                failures.append(failure)
                print(f"{slot_name(os_name)}: {failure}", file=sys.stderr)
                if result.stderr:
                    print(result.stderr.rstrip(), file=sys.stderr)
    status = "failed" if failures else "passed"
    write_slot(out, os_name, status, "; ".join(failures) if failures else None,
               archive.name, entries)
    return 1 if failures else 0


def run_command(args):
    out = Path(args.out_dir)
    try:
        status = run_release(archive_accept.Runner(), args.os, Path(args.archive_dir),
                             Path(args.source), out)
    except (Refusal, OSError, zipfile.BadZipFile, tarfile.ReadError) as refusal:
        out.mkdir(parents=True, exist_ok=True)
        write_slot(out, args.os, "failed", str(refusal))
        print(f"{slot_name(args.os)}: failed: {refusal}", file=sys.stderr)
        return 1
    print(f"{slot_name(args.os)}: {'passed' if status == 0 else 'failed'}")
    return status


def build_parser():
    parser = argparse.ArgumentParser(
        description="Run the Keiko release takes over one OS's extracted player archive.")
    commands = parser.add_subparsers(dest="command", required=True)
    run = commands.add_parser("run", help="run the takes and explore and write the slot")
    run.add_argument("--os", required=True, choices=("windows", "linux"))
    run.add_argument("--archive-dir", required=True,
                     help="the directory holding the packaging artifact")
    run.add_argument("--source", required=True,
                     help="the candidate checkout holding app/tests/keiko")
    run.add_argument("--out-dir", required=True,
                     help="the directory for the JSON documents and the slot file")
    run.set_defaults(func=run_command)
    return parser


def main(argv=None):
    args = build_parser().parse_args(argv)
    return args.func(args)


if __name__ == "__main__":
    sys.exit(main())
