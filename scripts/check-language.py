#!/usr/bin/env python3
"""Deterministic LANGUAGE.md P3 Sensor (Python 3 stdlib). Outputs section 8 format.

Usage:
    python3 scripts/check-language.py [--config <path>] [--root <dir>] [--staged]
                                      [--audit|--strict-audit|--self-test]
"""

from __future__ import annotations

import json
import os
import re
import subprocess
import sys
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parent))

from language_doc_check import check_document, push_finding  # noqa: E402
from language_rules import (  # noqa: E402
    REQUIRED_SETTINGS,
    SEV_ORDER,
    TEMPLATE_PROMPTS,
    Finding,
    Snapshot,
    compile_config,
    format_finding,
    norm_lf,
    parse_frontmatter,
    same_file,
)

REPO_ROOT = Path(__file__).resolve().parent.parent
S2_HEADING_RE = re.compile(r"^##\s+2\.\s+Project settings\b", re.IGNORECASE)
SEMVER_RE = re.compile(r"^\d+\.\d+\.\d+$")
SETTING_ID_RE = re.compile(r"^P(?:10|[1-9])$")


def check_meta(
    snapshot: Snapshot, config: dict[str, Any], findings: list[Finding]
) -> None:
    """Verify LANGUAGE.md version, populated P1-P10 rows, doc coverage, and links."""
    lang_rel = str(config.get("languageDoc") or "LANGUAGE.md")

    def err(sev: str, line: int, quote: str, fix: str) -> None:
        push_finding(findings, "error", "META", sev, lang_rel, line, quote, fix)

    raw_lang = snapshot.read_text(lang_rel)
    if raw_lang is None:
        err("Blocker", 1, lang_rel, "install LANGUAGE.md and fill section 2")
        return

    content = norm_lf(raw_lang)
    fm = parse_frontmatter(content)
    version = fm["fields"].get("version", "")
    if not fm["present"] or fm["malformed"] or not SEMVER_RE.match(version):
        err("Blocker", 1, version or "(missing version)", "declare semver version in frontmatter")
    elif config.get("expectedVersion") and version != config["expectedVersion"]:
        err(
            "Major",
            1,
            f"version: {version}",
            f'align with expectedVersion ({config["expectedVersion"]})',
        )

    in_s2 = False
    rows: dict[str, tuple[int, str]] = {}
    for idx, line in enumerate(content.split("\n"), start=1):
        if S2_HEADING_RE.match(line):
            in_s2 = True
            continue
        if in_s2 and line.startswith("## "):
            in_s2 = False
            continue
        stripped = line.strip()
        if not in_s2 or not stripped.startswith("|"):
            continue
        cells = [c.strip() for c in stripped.lstrip("|").rstrip("|").split("|")]
        setting_id = (cells[0] if cells else "").replace("*", "").strip()
        if len(cells) < 3 or not SETTING_ID_RE.match(setting_id):
            continue
        if len(cells) >= 4:
            val = " | ".join(cells[3:]).strip()
        else:
            lower = cells[2].lower()
            val = "" if any(lower.startswith(p) for p in TEMPLATE_PROMPTS) else cells[2]
        rows[setting_id] = (idx, val)

    for setting_id in REQUIRED_SETTINGS:
        rec = rows.get(setting_id)
        if rec is None:
            err("Blocker", 1, f"missing row {setting_id}", f"restore {setting_id} in section 2")
        elif not rec[1]:
            err("Blocker", rec[0], f"{setting_id} empty", f'fill {setting_id} (write "none" if unused)')

    p1_rec = rows.get("P1")
    if p1_rec and p1_rec[1]:
        p1_line, p1_val = p1_rec
        for doc in config.get("docs") or ():
            doc_path = str(doc["path"]).replace("\\", "/")
            if doc_path not in p1_val:
                err(
                    "Major",
                    p1_line,
                    f"{doc_path} missing from P1",
                    f"add {doc_path} to P1 or remove from config",
                )

    lang_base = os.path.basename(lang_rel)
    required_links = config.get("requiredLinksFrom")
    if required_links is None:
        required_links = ["AGENTS.md", "CONTRIBUTING.md", "docs/agents/harness.md"]
    for ref_rel in required_links:
        ref_text = snapshot.read_text(ref_rel)
        if ref_text is None:
            continue
        if lang_rel not in ref_text and lang_base not in ref_text:
            push_finding(
                findings,
                "error",
                "META",
                "Major",
                ref_rel,
                1,
                f"missing link to {lang_rel}",
                f"link {lang_rel} per section 1 step 3",
            )


def run_checks(
    root_dir: Path,
    config: dict[str, Any],
    staged: bool = False,
    snapshot: Snapshot | None = None,
) -> tuple[list[Finding], list[str], list[str]]:
    """Run META and per-document checks; return (findings, config_errors, unapplied)."""
    snap = snapshot if snapshot is not None else Snapshot(root_dir, staged=staged)
    findings: list[Finding] = []
    config_errors, compiled = compile_config(snap, config, findings)
    if config_errors:
        return [], config_errors, []
    heading_cache: dict[str, set[str] | None] = {}
    check_meta(snap, config, findings)
    for doc in config.get("docs") or ():
        check_document(snap, doc, config, compiled, findings, heading_cache)
    unapplied: list[str] = []
    if not compiled.avoided_terms:
        unapplied.append("C1 (no glossary.avoidedTerms)")
    if not compiled.private_res and not compiled.internal_term_res:
        unapplied.append("G1/G2-vocab (no P8 rules)")
    if compiled.token_re is None and not compiled.retired_tokens:
        unapplied.append("G3 (no P9 tokens)")
    return findings, [], unapplied


def parse_cli_args(args: list[str]) -> dict[str, Any]:
    """Parse CLI flags without exiting so callers and self-tests can inspect errors."""
    config_rel = ".harness/language-config.json"
    root_arg: str | None = None
    staged = False
    self_test = False
    strict_audit = False
    audit = False
    i = 0
    while i < len(args):
        arg = args[i]
        if arg in ("--config", "--root"):
            next_arg = args[i + 1] if i + 1 < len(args) else None
            if not next_arg or next_arg.startswith("-"):
                return {"error": f"{arg} requires a path"}
            if arg == "--config":
                config_rel = next_arg
            else:
                root_arg = next_arg
            i += 2
            continue
        if arg == "--staged":
            staged = True
        elif arg == "--self-test":
            self_test = True
        elif arg == "--strict-audit":
            strict_audit = True
        elif arg == "--audit":
            audit = True
        else:
            return {"error": f"unknown argument: {arg}"}
        i += 1
    return {
        "error": None,
        "config_rel": config_rel,
        "root_arg": root_arg,
        "staged": staged,
        "self_test": self_test,
        "strict_audit": strict_audit,
        "show_audit": strict_audit or audit,
    }


def _configure_stdio() -> None:
    for stream in (sys.stdout, sys.stderr):
        reconfigure = getattr(stream, "reconfigure", None)
        if callable(reconfigure):
            reconfigure(encoding="utf-8", errors="replace")


def main(argv: list[str] | None = None) -> int:
    """CLI entry point returning 0 on clean pass and 1 on any error."""
    _configure_stdio()
    cli = parse_cli_args(sys.argv[1:] if argv is None else argv)
    if cli["error"]:
        print(f'ERROR: {cli["error"]}', file=sys.stderr)
        return 1
    if cli["self_test"]:
        from language_selftest import run_self_test

        return run_self_test(
            run_checks, parse_cli_args, same_file, format_finding, Path(__file__)
        )

    root_dir = Path(cli["root_arg"]).resolve() if cli["root_arg"] else REPO_ROOT
    try:
        snapshot = Snapshot(root_dir, staged=cli["staged"])
    except (OSError, subprocess.CalledProcessError) as exc:
        print(f"ERROR: cannot read Git index: {exc}", file=sys.stderr)
        return 1

    raw_cfg = snapshot.read_text(cli["config_rel"])
    if raw_cfg is None:
        disk_cfg = (root_dir / cli["config_rel"]).resolve()
        if disk_cfg.is_file():
            try:
                raw_cfg = disk_cfg.read_text(encoding="utf-8")
            except (OSError, UnicodeDecodeError) as exc:
                print(f'ERROR: cannot read {cli["config_rel"]}: {exc}', file=sys.stderr)
                return 1
        else:
            print(
                f'ERROR: missing {cli["config_rel"]}. Run saira-setup to generate it.',
                file=sys.stderr,
            )
            return 1

    try:
        config = json.loads(raw_cfg)
    except json.JSONDecodeError as exc:
        print(f'ERROR: malformed JSON in {cli["config_rel"]}: {exc}', file=sys.stderr)
        return 1

    findings, config_errors, unapplied = run_checks(
        root_dir, config, staged=cli["staged"], snapshot=snapshot
    )
    if config_errors:
        for err in config_errors:
            print(f"ERROR: {err}", file=sys.stderr)
        return 1

    ordered = sorted(findings, key=lambda f: SEV_ORDER.get(f.severity, 9))
    errors = [
        f
        for f in ordered
        if f.kind == "error" or (cli["strict_audit"] and f.kind == "audit")
    ]
    audits = [] if cli["strict_audit"] else [f for f in ordered if f.kind == "audit"]
    for finding in errors:
        print(format_finding(finding), file=sys.stderr)
    if cli["show_audit"]:
        for finding in audits:
            print(format_finding(finding), file=sys.stderr)
    mode = "staged" if cli["staged"] else "worktree"
    print(
        f'\nChecked {len(config.get("docs") or ())} doc(s) ({mode}): '
        f"{len(errors)} error(s), {len(audits)} audit hit(s)."
    )
    if unapplied:
        print(f'Unapplied optional rules: {"; ".join(unapplied)}.')
    return 0 if not errors else 1


if __name__ == "__main__":
    raise SystemExit(main())
