"""Shared rules, parsers, snapshot reader, and config compiler for LANGUAGE.md.

`scripts/check-language.py` owns the CLI and META checks; this sibling module
holds the rule tables, Markdown helpers, worktree/staged snapshot reader,
glossary parser, and regex compiler so every authored script stays below the
repository's 20,000-byte ceiling.
"""

from __future__ import annotations

import os
import posixpath
import re
import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path
from typing import Any

REQUIRED_SETTINGS = (
    "P1", "P2", "P3", "P4", "P5", "P6", "P7", "P8", "P9", "P10",
)

TEMPLATE_PROMPTS = (
    "every reader-facing",
    "each kind of reader",
    "each command that checks",
    "where the glossary",
    "the product name",
    "each supported platform",
    "the texts allowed",
    "repositories, paths",
    "each allowed token",
    "spelling variant",
)

GENERIC_LINKS = frozenset({
    "here", "click here", "this link", "link", "read more", "more info",
})

CONTRACTIONS_RE = re.compile(
    r"\b(?:(?:aren|can|couldn|didn|doesn|don|hadn|hasn|haven|isn|mightn|"
    r"mustn|needn|shan|shouldn|wasn|weren|won|wouldn)'t|"
    r"(?:he|she|it|who)'(?:d|ll|s)|"
    r"(?:i|you|we|they)'(?:d|ll|re|ve|m)|"
    r"(?:let|that|there|what|where)'s)\b",
    re.IGNORECASE,
)

CRED_PATTERNS: tuple[tuple[str, re.Pattern[str]], ...] = (
    ("GitHub token", re.compile(r"\b(?:ghp|gho|ghu|ghs|ghr)_[A-Za-z0-9]{20,}\b")),
    ("GitHub PAT", re.compile(r"\bgithub_pat_[A-Za-z0-9_]{20,}\b")),
    ("AWS key", re.compile(r"\bAKIA[0-9A-Z]{16}\b")),
    ("API key", re.compile(r"\bsk-[A-Za-z0-9_-]{20,}\b")),
    ("Private key", re.compile(r"-----BEGIN [A-Z ]*PRIVATE KEY-----")),
)

AUDIT_RULES: tuple[tuple[str, str, bool, re.Pattern[str], str], ...] = (
    (
        "B7",
        "Major",
        False,
        re.compile(
            r"\b(?:powerful|fast|robust|seamless|lightweight|secure|intuitive|"
            r"scalable|pivotal|transformative|groundbreaking|crucial|vital|"
            r"important to note|empower|leverage|unlock|elevate|enhance|"
            r"streamline)\b",
            re.IGNORECASE,
        ),
        "replace judgment with evidence or delete",
    ),
    (
        "B8",
        "Major",
        False,
        re.compile(
            r"\b(?:may|might|usually|should work|in most cases)\b",
            re.IGNORECASE,
        ),
        "name the condition or link contract",
    ),
    (
        "D4",
        "Minor",
        False,
        re.compile(
            r"\b(?:simply|just|easy|easily|obviously|of course|basically|"
            r"please|note that)\b",
            re.IGNORECASE,
        ),
        "remove filler/difficulty judgment",
    ),
    (
        "D10",
        "Major",
        False,
        re.compile(r"\byou can\b", re.IGNORECASE),
        'use "you can" only for optional steps',
    ),
    (
        "D15",
        "Major",
        False,
        re.compile(
            r"\b(?:you may want|you might want|consider|recommended|should|must)\b",
            re.IGNORECASE,
        ),
        'state force directly; "must" only for requirements',
    ),
    (
        "D16",
        "Major",
        True,
        re.compile(
            r"\b(?:new|now|currently|latest|recently|above|below|previous|"
            r"left|right|top|bottom|we|our|us)\b",
            re.IGNORECASE,
        ),
        'anchor indexical to fixed version/section/UI label or "you"',
    ),
    (
        "D17",
        "Minor",
        False,
        re.compile(
            r"\b(?:you entered|you did not|you didn't|you forgot|you failed|sorry)\b",
            re.IGNORECASE,
        ),
        "state what went wrong and the fix without blame",
    ),
)

SEV_ORDER = {"Blocker": 0, "Major": 1, "Minor": 2}

CODE_SPAN_RE = re.compile(r"`+[^`]*`+")
LINK_INLINE_RE = re.compile(r"!?\[([^\]]*)\]\([^)]*\)")
QUOTE_RE = re.compile(r'"[^"]*"')
FENCE_RE = re.compile(r"^\s{0,3}(`{3,}|~{3,})(.*)$")
HEADING_RE = re.compile(r"^(#{1,6})\s+(.+?)\s*#*\s*$")
GLOSSARY_HEAD_RE = re.compile(r"^#{2,6}\s+(.+?)\s*#*\s*$")
GLOSSARY_TERM_RE = re.compile(r"^\s*(?:[-*+]\s+)?\*\*([^*]+)\*\*\s*(?:[:.\u2013-]|$)")
GLOSSARY_AVOID_RE = re.compile(
    r"(?:_Avoid_|\*Avoid\*|\*\*Avoid:?\*\*|\bAvoid)\s*:\s*(.+)$",
    re.IGNORECASE,
)
FM_FIELD_RE = re.compile(r"^([A-Za-z0-9_-]+):\s*(.*)$")


@dataclass(frozen=True)
class Finding:
    """One LANGUAGE.md section 8 finding emitted by hard or audit checks."""

    kind: str
    confidence: str
    rule: str
    severity: str
    file: str
    line: int
    quote: str
    fix: str


@dataclass(frozen=True)
class AvoidedTerm:
    """One compiled glossary avoided-term matcher."""

    pattern: re.Pattern[str]
    prefer: str


@dataclass(frozen=True)
class CompiledConfig:
    """Pre-compiled regexes and hygiene sets derived from language-config.json."""

    private_res: tuple[re.Pattern[str], ...]
    internal_term_res: tuple[re.Pattern[str], ...]
    forbid_issue_numbers: bool
    moving_branches: tuple[str, ...]
    repo_url_prefix: str | None
    token_re: re.Pattern[str] | None
    allowed_tokens_by_file: dict[str, frozenset[str]]
    retired_tokens: tuple[str, ...]
    avoided_terms: tuple[AvoidedTerm, ...]


class Snapshot:
    """Read-only view over either the working tree or the Git staged index."""

    def __init__(self, root_dir: Path, staged: bool = False) -> None:
        self.root_dir = root_dir.resolve()
        self.staged = staged
        self._staged_files: set[str] | None = None
        self._staged_dirs: set[str] | None = None
        self._text_cache: dict[str, str | None] = {}
        if staged:
            self._load_index()

    def _load_index(self) -> None:
        completed = subprocess.run(
            ["git", "ls-files", "-z"],
            cwd=self.root_dir,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            check=True,
        )
        files: set[str] = set()
        dirs: set[str] = {""}
        for raw in completed.stdout.split(b"\x00"):
            if not raw:
                continue
            rel = raw.decode("utf-8", "replace").replace("\\", "/")
            files.add(rel)
            cur = ""
            for part in rel.split("/")[:-1]:
                cur = f"{cur}/{part}" if cur else part
                dirs.add(cur)
        self._staged_files = files
        self._staged_dirs = dirs

    def rel_from(self, base_rel: str, target: str) -> str | None:
        """Resolve a repo-relative POSIX path from base_rel's directory."""
        clean = target.replace("\\", "/")
        base_dir = posixpath.dirname(base_rel.replace("\\", "/"))
        joined = (
            posixpath.normpath(posixpath.join(base_dir, clean))
            if base_dir
            else posixpath.normpath(clean)
        )
        if joined == ".":
            return ""
        if joined == ".." or joined.startswith("../") or joined.startswith("/"):
            return None
        return joined

    def exists(self, rel: str) -> bool:
        norm = rel.replace("\\", "/").strip("/")
        if self.staged:
            assert self._staged_files is not None and self._staged_dirs is not None
            return norm in self._staged_files or norm in self._staged_dirs
        return (self.root_dir / norm).exists() if norm else self.root_dir.exists()

    def is_file(self, rel: str) -> bool:
        norm = rel.replace("\\", "/").strip("/")
        if not norm:
            return False
        if self.staged:
            assert self._staged_files is not None
            return norm in self._staged_files
        return (self.root_dir / norm).is_file()

    def read_text(self, rel: str) -> str | None:
        norm = rel.replace("\\", "/").strip("/")
        if norm in self._text_cache:
            return self._text_cache[norm]
        if not self.is_file(norm):
            self._text_cache[norm] = None
            return None
        if self.staged:
            completed = subprocess.run(
                ["git", "show", f":{norm}"],
                cwd=self.root_dir,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
            )
            text = (
                completed.stdout.decode("utf-8", "replace")
                if completed.returncode == 0
                else None
            )
        else:
            text = (self.root_dir / norm).read_text(encoding="utf-8")
        self._text_cache[norm] = text
        return text


def norm_lf(text: str) -> str:
    """Normalize CRLF line endings to LF."""
    return text.replace("\r\n", "\n")


def strip_code(text: str) -> str:
    """Replace inline code spans with spaces of equal length."""
    return CODE_SPAN_RE.sub(lambda m: " " * len(m.group(0)), text)


def strip_links(text: str) -> str:
    """Replace Markdown links and images with their visible label text."""
    return LINK_INLINE_RE.sub(r"\1", text)


def strip_quotes(text: str) -> str:
    """Replace double-quoted strings with spaces of equal length."""
    return QUOTE_RE.sub(lambda m: " " * len(m.group(0)), text)


def same_file(a: str | Path | None, b: str | Path | None) -> bool:
    """Return True when two paths point to the same file across symlinks and case."""
    if not a or not b:
        return False

    def norm(raw: str | Path) -> str:
        resolved = os.path.abspath(str(raw))
        if os.path.exists(resolved):
            resolved = os.path.realpath(resolved)
        return resolved.lower() if sys.platform == "win32" else resolved

    return norm(a) == norm(b)


def slugify_heading(text: str) -> str:
    """Compute a GFM heading slug matching GitHub and scripts/docs_links.py."""
    cleaned = text.strip().lower()
    cleaned = re.sub(r"`([^`]+)`", r"\1", cleaned)
    cleaned = re.sub(r"\[([^\]]+)\]\([^)]+\)", r"\1", cleaned)
    kept = "".join(ch for ch in cleaned if ch.isalnum() or ch in " -_")
    return kept.replace(" ", "-")


def parse_frontmatter(text: str) -> dict[str, Any]:
    """Parse YAML-style frontmatter key/value pairs at the top of a Markdown file."""
    src = norm_lf(text)
    if not src.startswith("---\n"):
        return {"present": False, "malformed": False, "fields": {}, "body_start_line": 1}
    end = src.find("\n---\n", 4)
    end_len = 5
    if end == -1 and src.endswith("\n---"):
        end = len(src) - 4
        end_len = 4
    if end == -1:
        return {"present": True, "malformed": True, "fields": {}, "body_start_line": 1}
    fields: dict[str, str] = {}
    for raw in src[4:end].split("\n"):
        stripped = raw.strip()
        if not stripped or stripped.startswith("#"):
            continue
        match = FM_FIELD_RE.match(stripped)
        if match:
            val = match.group(2).strip()
            if len(val) >= 2 and val[0] == val[-1] and val[0] in ("'", '"'):
                val = val[1:-1]
            fields[match.group(1)] = val
    body_start_line = len(src[: end + end_len].split("\n"))
    return {
        "present": True,
        "malformed": False,
        "fields": fields,
        "body_start_line": body_start_line,
    }


def extract_heading_slugs(text: str) -> set[str]:
    """Extract all GFM heading anchors in a Markdown file, ignoring code fences."""
    lines = norm_lf(text).split("\n")
    slugs: set[str] = set()
    counts: dict[str, int] = {}
    fence: tuple[str, int] | None = None
    start = parse_frontmatter(text)["body_start_line"] - 1
    for line in lines[start:]:
        f_match = FENCE_RE.match(line)
        if f_match:
            marker, info = f_match.group(1), f_match.group(2).strip()
            if fence is None:
                fence = (marker[0], len(marker))
            elif marker[0] == fence[0] and len(marker) >= fence[1] and info == "":
                fence = None
            continue
        if fence is not None:
            continue
        h_match = HEADING_RE.match(line)
        if not h_match:
            continue
        base = slugify_heading(h_match.group(2))
        seen = counts.get(base, 0)
        counts[base] = seen + 1
        slugs.add(base if seen == 0 else f"{base}-{seen}")
    return slugs


def parse_glossary_avoided_text(raw_text: str | None) -> list[dict[str, str]]:
    """Extract avoided terms under headings, bullets, or bold terms in GLOSSARY.md."""
    if not raw_text:
        return []
    entries: list[dict[str, str]] = []
    current_term: str | None = None
    fence: tuple[str, int] | None = None
    for line in norm_lf(raw_text).split("\n"):
        f_match = FENCE_RE.match(line)
        if f_match:
            marker, info = f_match.group(1), f_match.group(2).strip()
            if fence is None:
                fence = (marker[0], len(marker))
            elif marker[0] == fence[0] and len(marker) >= fence[1] and info == "":
                fence = None
            continue
        if fence is not None:
            continue
        head_m = GLOSSARY_HEAD_RE.match(line)
        if head_m:
            current_term = re.sub(r"[`*_]", "", head_m.group(1)).strip()
            continue
        term_m = GLOSSARY_TERM_RE.match(line)
        if term_m:
            current_term = term_m.group(1).strip()
        avoid_m = GLOSSARY_AVOID_RE.search(line)
        if not avoid_m:
            continue
        raw_list = re.sub(r"\.\s*$", "", avoid_m.group(1))
        for part in re.split(r"[,;]", raw_list):
            cleaned = re.sub(r"^\s*(?:or|and)\s+", "", part, flags=re.IGNORECASE)
            cleaned = re.sub(r"\([^)]*\)", "", cleaned)
            cleaned = cleaned.strip(" \t\"'`*_")
            if cleaned and cleaned.lower() != "none":
                entries.append(
                    {"avoid": cleaned, "prefer": current_term or "the glossary term"}
                )
    return entries


def _compile_re(
    pattern: str, flags: int, label: str, errors: list[str]
) -> re.Pattern[str] | None:
    try:
        return re.compile(pattern, flags)
    except re.error as exc:
        errors.append(f'invalid regex in {label} ("{pattern}"): {exc}')
        return None


def compile_config(
    snapshot: Snapshot, config: dict[str, Any], findings: list[Finding] | None = None
) -> tuple[list[str], CompiledConfig]:
    """Validate and compile regex rules from a parsed language-config.json."""
    errors: list[str] = []
    hygiene = config.get("publicHygiene") or {}
    glossary_cfg = config.get("glossary") or {}

    private_res = tuple(
        pat
        for raw in (hygiene.get("privatePatterns") or [])
        if (pat := _compile_re(raw, re.IGNORECASE, "privatePatterns", errors)) is not None
    )
    internal_term_res = tuple(
        pat
        for raw in (hygiene.get("internalTerms") or [])
        if (
            pat := _compile_re(
                rf"\b{re.escape(raw)}\b", re.IGNORECASE, "internalTerms", errors
            )
        )
        is not None
    )

    raw_avoided = list(glossary_cfg.get("avoidedTerms") or [])
    if glossary_cfg.get("autoParse"):
        g_path = str(glossary_cfg.get("path") or "GLOSSARY.md")
        g_text = snapshot.read_text(g_path)
        if g_text is None:
            if findings is not None:
                findings.append(
                    Finding(
                        kind="error",
                        confidence="CONFIRMED",
                        rule="META",
                        severity="Blocker",
                        file=g_path,
                        line=1,
                        quote=g_path,
                        fix="create GLOSSARY.md or disable glossary.autoParse",
                    )
                )
        else:
            parsed = parse_glossary_avoided_text(g_text)
            if not parsed and not raw_avoided and findings is not None:
                findings.append(
                    Finding(
                        kind="error",
                        confidence="CONFIRMED",
                        rule="META",
                        severity="Major",
                        file=g_path,
                        line=1,
                        quote="0 avoided terms parsed",
                        fix='use "_Avoid_: term1, term2" syntax in GLOSSARY.md or list glossary.avoidedTerms',
                    )
                )
            raw_avoided.extend(parsed)

    seen_avoid: set[str] = set()
    avoided_list: list[AvoidedTerm] = []
    for entry in raw_avoided:
        avoid = entry if isinstance(entry, str) else entry.get("avoid", "")
        if not avoid:
            continue
        key = avoid.lower()
        if key in seen_avoid:
            continue
        seen_avoid.add(key)
        pat = _compile_re(
            rf"\b{re.escape(avoid)}\b", re.IGNORECASE, "glossary.avoidedTerms", errors
        )
        if pat is not None:
            prefer = (
                "the glossary term"
                if isinstance(entry, str)
                else f'"{entry.get("prefer", "")}"'
            )
            avoided_list.append(AvoidedTerm(pattern=pat, prefer=prefer))

    token_pattern = hygiene.get("tokenPattern")
    token_re = (
        _compile_re(token_pattern, 0, "tokenPattern", errors) if token_pattern else None
    )

    allowed_tokens_by_file = {
        k.replace("\\", "/"): frozenset(v or ())
        for k, v in (hygiene.get("allowedTokensByFile") or {}).items()
    }
    moving_branches = tuple(hygiene.get("forbidMovingBranches") or ("main", "master"))
    retired_tokens = tuple(t for t in (hygiene.get("retiredTokens") or ()) if t)
    raw_prefix = hygiene.get("repoUrlPrefix")
    repo_url_prefix = str(raw_prefix).rstrip("/") if raw_prefix else None

    compiled = CompiledConfig(
        private_res=private_res,
        internal_term_res=internal_term_res,
        forbid_issue_numbers=bool(hygiene.get("forbidIssueNumbers", False)),
        moving_branches=moving_branches,
        repo_url_prefix=repo_url_prefix,
        token_re=token_re,
        allowed_tokens_by_file=allowed_tokens_by_file,
        retired_tokens=retired_tokens,
        avoided_terms=tuple(avoided_list),
    )
    return errors, compiled


def format_finding(finding: Finding) -> str:
    """Format a Finding in LANGUAGE.md section 8 single-line format."""
    prefix = "[AUDIT] " if finding.kind == "audit" else ""
    return (
        f"{prefix}{finding.rule} {finding.severity} {finding.confidence} "
        f'{finding.file}:{finding.line} "{finding.quote}" \u2192 {finding.fix}'
    )
