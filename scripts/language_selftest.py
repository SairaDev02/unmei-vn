"""Fault-injection sensitivity self-test suite for scripts/check-language.py.

Kept in its own sibling module so every authored script stays below the
repository's 20,000-byte ceiling (`scripts/check-staged-token-limit.py`).
"""

from __future__ import annotations

import shutil
import subprocess
import sys
import tempfile
from pathlib import Path
from typing import Any, Callable


def _create_fixture(root: Path) -> dict[str, Any]:
    lang = (
        "---\n"
        "title: Language standards\n"
        "version: 8.0.0\n"
        "---\n"
        "# Language standards\n\n"
        "## 2. Project settings\n"
        "| ID | Setting | What to record | Value |\n"
        "| --- | --- | --- | --- |\n"
        "| P1 | Texts | Docs | `README.md` (public), `GUIDE.md` (public) |\n"
        "| P2 | Audiences | Readers | New users |\n"
        "| P3 | Checks | Cmds | `python3 scripts/check-language.py` |\n"
        "| P4 | Authority | Contracts | `GLOSSARY.md` |\n"
        "| P5 | Names | Names | `demo-cli` |\n"
        "| P6 | Platforms | OS | Linux, Windows |\n"
        "| P7 | Copies | Copies | none |\n"
        "| P8 | Private | Private | `internal.corp`, `internal-bot` |\n"
        "| P9 | Tokens | Tokens | none |\n"
        "| P10 | Style | Style | American, no contractions, 0 em dashes |\n"
    )
    readme = (
        "# Demo CLI\n\n"
        "Run the tool to validate configuration files.\n\n"
        "## 10. Known limits\n\n"
        "1. Download the archive.\n"
        "2. Extract the binary.\n\n"
        "```console\n"
        "$ demo-cli check\n"
        "OK\n"
        "```\n\n"
        "Read [the glossary](GLOSSARY.md#terms--aliases) or [section 10](#10-known-limits) "
        "or [releases](https://github.com/org/demo/releases).\n\n"
        "| Command | Result |\n"
        "| --- | --- |\n"
        "| `demo-cli check` | Exits 0. |\n\n"
        "![CLI badge](diagram.png)\n"
    )
    guide = (
        "# User Guide\n\n"
        "Follow [the README](README.md#10-known-limits) or "
        "[tagged spec](https://github.com/org/demo/blob/v1.0.0/SPEC.md).\n"
    )
    glossary = (
        "# Glossary\n\n"
        "## Terms & Aliases\n\n"
        "- **Save slot**: one saved state. _Avoid_: \"save file\", `slot_file`.\n\n"
        "**Content pack**:\n"
        "One playable directory.\n"
        "_Avoid_: game folder; mod\n"
    )
    (root / "LANGUAGE.md").write_text(lang, encoding="utf-8")
    (root / "README.md").write_text(readme, encoding="utf-8")
    (root / "GUIDE.md").write_text(guide, encoding="utf-8")
    (root / "GLOSSARY.md").write_text(glossary, encoding="utf-8")
    (root / "AGENTS.md").write_text("# AGENTS\n\nFollow `LANGUAGE.md`.\n", encoding="utf-8")
    (root / "diagram.png").write_text("stub", encoding="utf-8")
    return {
        "languageDoc": "LANGUAGE.md",
        "expectedVersion": "8.0.0",
        "requiredLinksFrom": ["AGENTS.md"],
        "docs": [
            {"path": "README.md", "public": True, "timeStamped": False, "allowImages": True},
            {"path": "GUIDE.md", "public": True, "timeStamped": False},
        ],
        "glossary": {"path": "GLOSSARY.md", "autoParse": True, "avoidedTerms": []},
        "style": {
            "maxEmDashesPerParagraph": 0,
            "allowContractions": False,
            "allowImages": False,
            "maxProcedureSteps": 7,
            "maxSentenceWords": 25,
            "allowedFenceTags": [],
        },
        "publicHygiene": {
            "privatePatterns": [r"internal\.corp"],
            "internalTerms": ["internal-bot"],
            "forbidIssueNumbers": True,
            "forbidMovingBranches": ["main"],
            "repoUrlPrefix": "https://github.com/org/demo",
            "tokenPattern": r"\{\{[A-Z0-9_]+\}\}",
            "allowedTokensByFile": {},
            "retiredTokens": ["{{OLD_TOKEN}}"],
        },
        "strictRules": [],
    }


def _append(root: Path, text: str, file: str = "README.md") -> None:
    target = root / file
    target.write_text(target.read_text(encoding="utf-8") + f"\n{text}\n", encoding="utf-8")


def _test_staged_cases(
    run_checks: Callable[..., tuple[list[Any], list[str], list[str]]],
    format_finding: Callable[[Any], str],
) -> list[tuple[str, bool, str]]:
    out: list[tuple[str, bool, str]] = []

    lbl1 = "--staged ignores unstaged working-tree error"
    tmp1 = Path(tempfile.mkdtemp(prefix="saira-lang-staged1-"))
    try:
        cfg = _create_fixture(tmp1)
        subprocess.run(["git", "init", "-q"], cwd=tmp1, check=True, capture_output=True)
        subprocess.run(
            ["git", "-c", "core.autocrlf=false", "add", "."],
            cwd=tmp1,
            check=True,
            capture_output=True,
        )
        _append(tmp1, "Unstaged bad \u2014 dash.")
        findings, errs, _ = run_checks(tmp1, cfg, staged=True)
        hard = [f for f in findings if f.kind == "error"]
        if errs or hard:
            detail = "; ".join(errs) or " | ".join(format_finding(f) for f in hard)
            out.append((lbl1, False, detail))
        else:
            out.append((lbl1, True, ""))
    except Exception as exc:
        out.append((lbl1, False, str(exc)))
    finally:
        shutil.rmtree(tmp1, ignore_errors=True)

    lbl2 = "--staged catches staged index error despite clean worktree"
    tmp2 = Path(tempfile.mkdtemp(prefix="saira-lang-staged2-"))
    try:
        cfg = _create_fixture(tmp2)
        subprocess.run(["git", "init", "-q"], cwd=tmp2, check=True, capture_output=True)
        _append(tmp2, "Staged bad \u2014 dash.")
        subprocess.run(
            ["git", "-c", "core.autocrlf=false", "add", "."],
            cwd=tmp2,
            check=True,
            capture_output=True,
        )
        readme = tmp2 / "README.md"
        readme.write_text(
            readme.read_text(encoding="utf-8").replace("Staged bad \u2014 dash.", "Clean."),
            encoding="utf-8",
        )
        findings, errs, _ = run_checks(tmp2, cfg, staged=True)
        hard = [f for f in findings if f.kind == "error"]
        if errs or not any(f.rule == "E3" for f in hard):
            out.append((lbl2, False, "expected staged E3 defect despite clean worktree"))
        else:
            out.append((lbl2, True, ""))
    except Exception as exc:
        out.append((lbl2, False, str(exc)))
    finally:
        shutil.rmtree(tmp2, ignore_errors=True)

    return out


def run_self_test(
    run_checks: Callable[..., tuple[list[Any], list[str], list[str]]],
    parse_cli_args: Callable[[list[str]], dict[str, Any]],
    same_file: Callable[[Any, Any], bool],
    format_finding: Callable[[Any], str],
    script_path: Path,
) -> int:
    """Execute sensitivity cases and print a summary; return 0 on full pass."""
    results: list[tuple[str, bool, str]] = []

    def case(
        label: str,
        mutate: Callable[[Path, dict[str, Any]], None],
        rule: str | None,
        kind: str = "error",
        expect_fix: str | None = None,
    ) -> None:
        tmp = Path(tempfile.mkdtemp(prefix="saira-lang-test-"))
        try:
            cfg = _create_fixture(tmp)
            mutate(tmp, cfg)
            findings, config_errors, _ = run_checks(tmp, cfg)
            if kind == "configError":
                if not config_errors:
                    raise AssertionError("expected configError")
            else:
                if config_errors:
                    raise AssertionError("; ".join(config_errors))
                hits = [f for f in findings if f.kind == kind]
                if rule is None and hits:
                    joined = " | ".join(format_finding(f) for f in hits)
                    raise AssertionError(f"expected 0 {kind}s, got {joined}")
                if rule is not None:
                    matched = [f for f in hits if f.rule == rule]
                    if not matched:
                        joined = " | ".join(format_finding(f) for f in findings) or "(none)"
                        raise AssertionError(f"expected {kind} {rule}, got {joined}")
                    if expect_fix and not any(expect_fix in f.fix for f in matched):
                        raise AssertionError(
                            f'expected fix containing "{expect_fix}", got {matched[0].fix}'
                        )
            results.append((label, True, ""))
        except Exception as exc:
            results.append((label, False, str(exc)))
        finally:
            shutil.rmtree(tmp, ignore_errors=True)

    case(
        "clean fixture (numbered anchor, /releases, v1.0.0 tag, per-doc allowImages) passes",
        lambda _d, _c: None,
        None,
        "error",
    )
    case("clean fixture passes (0 audits)", lambda _d, _c: None, None, "audit")
    case(
        "META empty P7",
        lambda d, _c: (d / "LANGUAGE.md").write_text(
            (d / "LANGUAGE.md")
            .read_text(encoding="utf-8")
            .replace("| P7 | Copies | Copies | none |", "| P7 | Copies | Copies |  |"),
            encoding="utf-8",
        ),
        "META",
    )

    def _omit_from_p1(d: Path, c: dict[str, Any]) -> None:
        (d / "EXTRA.md").write_text("# Extra\n\nBody.\n", encoding="utf-8")
        c["docs"].append({"path": "EXTRA.md", "public": True})

    case("META doc omitted from P1", _omit_from_p1, "META")
    case(
        "META missing AGENTS pointer",
        lambda d, _c: (d / "AGENTS.md").write_text("# AGENTS\n\nNone.\n", encoding="utf-8"),
        "META",
    )
    case(
        "META glossary.autoParse fails loud on 0 parsed terms",
        lambda d, _c: (d / "GLOSSARY.md").write_text(
            "# Glossary\n\nNo avoid lines.\n", encoding="utf-8"
        ),
        "META",
    )

    snippet_cases: list[tuple[str, str, str | None, str, str, str | None]] = [
        ("F1 duplicate H1", "# Second H1", "F1", "error", "README.md", None),
        ("F3 untagged fence", "```\necho hi\n```", "F3", "error", "README.md", None),
        ("F3 console without \"$ \"", "```console\ndemo-cli check\n```", "F3", "error", "README.md", None),
        ("F6 generic link", "Click [here](GLOSSARY.md).", "F6", "error", "README.md", None),
        ("F7 broken anchor", "See [bad](GLOSSARY.md#missing).", "F7", "error", "README.md", None),
        (
            "F7 absolute untagged tree link",
            "See [doc](https://github.com/org/demo/blob/dev/README.md).",
            "F7",
            "error",
            "README.md",
            None,
        ),
        ("F8 missing alt text on allowed doc", "![](diagram.png)", "F8", "error", "README.md", None),
        (
            "F8 forbids image on doc inheriting global false",
            "![Diagram](diagram.png)",
            "F8",
            "error",
            "GUIDE.md",
            None,
        ),
        ("F14 table without separator", "| A | B |\n| 1 | 2 |", "F14", "error", "README.md", None),
        ("E3 em dash in prose", "Bad \u2014 dash.", "E3", "error", "README.md", None),
        ("E3 em dash in heading", "## Bad \u2014 Heading", "E3", "error", "README.md", None),
        ("E3 em dash in table", "| Col |\n| --- |\n| Bad \u2014 cell |", "E3", "error", "README.md", None),
        ("E5 contraction", "Do not skip; it's required.", "E5", "error", "README.md", None),
        (
            "G1 P8 private leak in link URL",
            "See [mirror](https://internal.corp/repo).",
            "G1",
            "error",
            "README.md",
            None,
        ),
        ("G2 issue number in prose", "Tracked in #123.", "G2", "error", "README.md", None),
        ("G2 P8 internal term", "Run internal-bot first.", "G2", "error", "README.md", None),
        (
            "G2 skips reference-link definition",
            "[sec10]: https://example.com/guide#10-section",
            None,
            "error",
            "README.md",
            None,
        ),
        ("G3 retired P9 token", "Token {{OLD_TOKEN}} here.", "G3", "error", "README.md", None),
        ("G4 credential leak", "Token ghp_1234567890abcdefghij1234567890.", "G4", "error", "README.md", None),
        (
            "G5 raw main URL in fence",
            "```sh\ncurl https://raw.githubusercontent.com/org/demo/main/a.sh\n```",
            "G5",
            "error",
            "README.md",
            None,
        ),
        ("H2 >7 steps", "1. A.\n2. B.\n3. C.\n4. D.\n5. E.\n6. F.\n7. G.\n8. H.", "H2", "error", "README.md", None),
        (
            "D1 multi-bullet no false positive",
            "- One short bullet item\n- Two short bullet item\n- Three short bullet item\n- Four short bullet item\n- Five short bullet item",
            None,
            "audit",
            "README.md",
            None,
        ),
        (
            "ignores code spans/fences",
            "Use `don't` or `simply`.\n\n```sh\necho \"it's powerful\"\n```",
            None,
            "error",
            "README.md",
            None,
        ),
        (
            "C1 auto-parsed from bulleted GLOSSARY.md _Avoid_:",
            "Open the save file.",
            "C1",
            "audit",
            "README.md",
            "Save slot",
        ),
        (
            "C1 auto-parsed from bold-paragraph GLOSSARY.md _Avoid_:",
            "Open the game folder.",
            "C1",
            "audit",
            "README.md",
            "Content pack",
        ),
        ("D15 audit question in step", "1. Want faster builds?", "D15", "audit", "README.md", None),
    ]
    for label, snippet, rule, kind, file, expect_fix in snippet_cases:
        case(
            label,
            lambda d, _c, s=snippet, f=file: _append(d, s, f),
            rule,
            kind,
            expect_fix,
        )

    def _promote_d4(d: Path, c: dict[str, Any]) -> None:
        c["strictRules"] = ["D4"]
        _append(d, "Simply run the command.")

    case("strictRules promotes D4", _promote_d4, "D4")

    def _bad_regex(_d: Path, c: dict[str, Any]) -> None:
        c["publicHygiene"]["privatePatterns"] = ["[unclosed"]

    case("invalid regex -> configError", _bad_regex, None, "configError")

    results.extend(_test_staged_cases(run_checks, format_finding))
    results.append(
        ("rejects bare --config", bool(parse_cli_args(["--config", "--audit"]).get("error")), "")
    )
    results.append(
        ("rejects bare --root", bool(parse_cli_args(["--root", "--staged"]).get("error")), "")
    )
    results.append(
        ("rejects unknown flag", bool(parse_cli_args(["--stged"]).get("error")), "")
    )
    parsed_cli = parse_cli_args(["--root", "repo", "--staged", "--audit"])
    results.append(
        (
            "parses --root and --staged",
            not parsed_cli.get("error")
            and parsed_cli.get("root_arg") == "repo"
            and bool(parsed_cli.get("staged"))
            and bool(parsed_cli.get("show_audit")),
            "",
        )
    )
    raw_self = str(script_path.resolve())
    if sys.platform == "win32" and len(raw_self) >= 2 and raw_self[1] == ":":
        swapped = (
            raw_self[0].lower() if raw_self[0].isupper() else raw_self[0].upper()
        ) + raw_self[1:]
    else:
        swapped = raw_self
    results.append(("sameFile drive-case norm", same_file(raw_self, swapped), ""))

    failed = [r for r in results if not r[1]]
    for label, passed, detail in results:
        suffix = f" -> {detail}" if detail else ""
        print(f'[{"PASS" if passed else "FAIL"}] {label}{suffix}')
    print(f"\nSelf-test summary: {len(results) - len(failed)}/{len(results)} passed.")
    return 0 if not failed else 1
