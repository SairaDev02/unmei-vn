"""Per-document mechanical checks and section 7 audit triggers for LANGUAGE.md.

Split from `scripts/check-language.py` so every authored script stays well
below the repository's 20,000-byte ceiling (`scripts/check-staged-token-limit.py`).
"""

from __future__ import annotations

import re
from typing import Any

from language_rules import (
    AUDIT_RULES,
    CONTRACTIONS_RE,
    CRED_PATTERNS,
    FENCE_RE,
    GENERIC_LINKS,
    HEADING_RE,
    CompiledConfig,
    Finding,
    Snapshot,
    extract_heading_slugs,
    norm_lf,
    parse_frontmatter,
    strip_code,
    strip_links,
    strip_quotes,
)

URL_RE = re.compile(r"https?://[^\s)>\"'`]+", re.IGNORECASE)
ISSUE_NUM_RE = re.compile(r"(?:^|[\s(])#[0-9]+\b")
STEP_RE = re.compile(r"^\d+\.\s+")
BULLET_RE = re.compile(r"^\s*[-*+]\s+")
HR_RE = re.compile(r"^[-*_]{3,}$")
TABLE_ROW_RE = re.compile(r"^\|.*\|$")
TABLE_SEP_RE = re.compile(r"^\|[\s:-]+(?:\|[\s:-]+)*\|$")
REF_DEF_RE = re.compile(r"^\s*\[[^\]]+\]:\s*<?(\S+?)>?(?:\s|$)")
IMAGE_RE = re.compile(r"!\[([^\]]*)\]\(([^)]+)\)")
INLINE_LINK_RE = re.compile(r"(?<!!)\[([^\]]+)\]\(([^)]+)\)")
SENTENCE_SPLIT_RE = re.compile(r"(?<=[.!?])\s+")
WORD_CHAR_RE = re.compile(r"[A-Za-z0-9]")
CONSOLE_PROMPT_RE = re.compile(r"^\$\s+\S")
TREE_LINK_RE = re.compile(r"^/(?:blob|tree)/", re.IGNORECASE)
RELEASE_TAG_RE = re.compile(
    r"/(?:blob|tree)/v?\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?(?:/|$|#)",
    re.IGNORECASE,
)


def push_finding(
    findings: list[Finding],
    kind: str,
    rule: str,
    severity: str,
    file: str,
    line: int,
    quote: str,
    fix: str,
) -> None:
    """Append one Finding with CONFIRMED (hard error) or PLAUSIBLE (audit) confidence."""
    findings.append(
        Finding(
            kind=kind,
            confidence="PLAUSIBLE" if kind == "audit" else "CONFIRMED",
            rule=rule,
            severity=severity,
            file=file,
            line=line,
            quote=quote,
            fix=fix,
        )
    )


def _check_em_dashes(text: str, max_em: int, emit: Any, line_num: int) -> None:
    count = strip_code(text).count("\u2014")
    if count > max_em:
        fix = (
            "replace em dash (P10 allows 0)"
            if max_em == 0
            else f"at most {max_em} em dash(es)"
        )
        emit("error", "E3", "Minor", line_num, f"{count} em dash(es)", fix)


def _check_moving_url(
    url: str, branches: tuple[str, ...], emit: Any, line_num: int
) -> bool:
    for branch in branches:
        esc = re.escape(branch)
        pat = (
            rf"(?:(?:/(?:blob|tree)/{esc}(?:/|$|#))|"
            rf"(?:raw\.githubusercontent\.com/[^/]+/[^/]+/{esc}/))"
        )
        if re.search(pat, url, re.IGNORECASE):
            emit(
                "error",
                "G5",
                "Major",
                line_num,
                url,
                f'use relative link or release tag, not "{branch}"',
            )
            return True
    return False


def _check_public_line(
    rel_path: str,
    line_num: int,
    text: str,
    compiled: CompiledConfig,
    emit: Any,
    inside_code: bool,
    is_ref_def: bool,
) -> None:
    for pat in compiled.private_res:
        for match in pat.finditer(text):
            emit("error", "G1", "Blocker", line_num, match.group(0), "remove P8 private ref")

    if not inside_code and not is_ref_def:
        link_stripped = strip_links(text)
        if compiled.forbid_issue_numbers:
            for match in ISSUE_NUM_RE.finditer(link_stripped):
                emit(
                    "error",
                    "G2",
                    "Blocker",
                    line_num,
                    match.group(0).strip(),
                    "remove internal issue number",
                )
        for pat in compiled.internal_term_res:
            for match in pat.finditer(link_stripped):
                emit("error", "G2", "Blocker", line_num, match.group(0), "remove P8 internal term")

    for retired in compiled.retired_tokens:
        if retired in text:
            emit("error", "G3", "Blocker", line_num, retired, "remove retired P9 token")

    if compiled.token_re is not None:
        allowed = compiled.allowed_tokens_by_file.get(rel_path, frozenset())
        for match in compiled.token_re.finditer(text):
            if match.group(0) not in allowed:
                emit(
                    "error",
                    "G3",
                    "Blocker",
                    line_num,
                    match.group(0),
                    f"token not allowed in {rel_path}",
                )

    if inside_code:
        for match in URL_RE.finditer(text):
            _check_moving_url(match.group(0), compiled.moving_branches, emit, line_num)


def check_document(
    snapshot: Snapshot,
    doc_entry: dict[str, Any],
    config: dict[str, Any],
    compiled: CompiledConfig,
    findings: list[Finding],
    heading_cache: dict[str, set[str] | None],
) -> None:
    """Run all mechanical hard checks and section 7 audit triggers on one doc."""
    rel_path = str(doc_entry["path"]).replace("\\", "/")

    def emit(kind: str, rule: str, sev: str, line: int, quote: str, fix: str) -> None:
        push_finding(findings, kind, rule, sev, rel_path, line, quote, fix)

    raw_text = snapshot.read_text(rel_path)
    if raw_text is None:
        emit("error", "META", "Blocker", 1, rel_path, f"create {rel_path} or remove it from config docs")
        return

    raw = norm_lf(raw_text)
    lines = raw.split("\n")
    fm = parse_frontmatter(raw)
    style = config.get("style") or {}
    is_public = bool(doc_entry.get("public", False))
    is_time_stamped = bool(doc_entry.get("timeStamped", False))
    max_em = int(style["maxEmDashesPerParagraph"]) if "maxEmDashesPerParagraph" in style else 2
    allow_contractions = bool(style.get("allowContractions", False))
    allow_images = bool(
        doc_entry["allowImages"]
        if "allowImages" in doc_entry
        else style.get("allowImages", True)
    )
    max_steps = int(style["maxProcedureSteps"]) if "maxProcedureSteps" in style else 7
    max_words = int(style["maxSentenceWords"]) if "maxSentenceWords" in style else 25
    allowed_tags = {str(t).lower() for t in (style.get("allowedFenceTags") or ())}
    strict = set(config.get("strictRules") or ())

    fence: dict[str, Any] | None = None
    h1_count = 0
    first_h1: str | None = None
    first_h1_line = 1
    para: list[str] = []
    para_line = 1
    step_count = 0
    step_start = 1
    step_reported = False
    in_step = False
    prev_blank = False
    in_table = False

    def flush_para() -> None:
        if not para:
            return
        joined = " ".join(para)
        _check_em_dashes(joined, max_em, emit, para_line)
        prose = strip_links(strip_code(joined))
        prose = re.sub(r"^\s*(?:[-*+]|\d+\.)\s+", "", prose)
        prose = re.sub(r"\s+", " ", prose).strip()
        if prose and not prose.startswith("|"):
            d1_kind = "error" if "D1" in strict else "audit"
            for sentence in SENTENCE_SPLIT_RE.split(prose):
                words = [w for w in sentence.split() if WORD_CHAR_RE.search(w)]
                if len(words) > max_words:
                    emit(
                        d1_kind,
                        "D1",
                        "Minor",
                        para_line,
                        f"{len(words)} words: {sentence[:50]}",
                        f"split sentence over {max_words} words",
                    )
                if ";" in sentence:
                    emit(
                        d1_kind,
                        "D1",
                        "Minor",
                        para_line,
                        sentence[:50],
                        "split sentence joined by a semicolon",
                    )
        para.clear()

    def get_slugs(target_rel: str) -> set[str] | None:
        if target_rel not in heading_cache:
            content = snapshot.read_text(target_rel)
            heading_cache[target_rel] = (
                extract_heading_slugs(content) if content is not None else None
            )
        return heading_cache[target_rel]

    start_idx = fm["body_start_line"] - 1
    for i in range(start_idx, len(lines)):
        line_num = i + 1
        line = lines[i]

        for name, pat in CRED_PATTERNS:
            for match in pat.finditer(line):
                if "..." not in match.group(0):
                    emit(
                        "error",
                        "G4",
                        "Blocker",
                        line_num,
                        match.group(0)[:24],
                        f"remove {name}; use truncated placeholder",
                    )

        f_match = FENCE_RE.match(line)
        if f_match:
            flush_para()
            marker, info = f_match.group(1), f_match.group(2).strip()
            if fence is None:
                tag = (info.split()[0] if info else "").lower()
                fence = {
                    "ch": marker[0],
                    "len": len(marker),
                    "tag": tag,
                    "start_line": line_num,
                    "non_empty": 0,
                    "has_prompt": False,
                }
                if not tag:
                    emit("error", "F3", "Minor", line_num, line.strip(), "add code fence language tag")
                elif allowed_tags and tag not in allowed_tags:
                    allowed_str = ", ".join(sorted(allowed_tags))
                    emit("error", "F3", "Minor", line_num, tag, f"use P10 tag ({allowed_str})")
            elif marker[0] == fence["ch"] and len(marker) >= fence["len"] and info == "":
                if fence["tag"] == "console" and fence["non_empty"] > 0 and not fence["has_prompt"]:
                    emit(
                        "error",
                        "F3",
                        "Minor",
                        fence["start_line"],
                        "```console",
                        'prefix console commands with "$ " or use shell tag',
                    )
                fence = None
            prev_blank = False
            continue

        if fence is not None:
            if line.strip():
                fence["non_empty"] += 1
            if CONSOLE_PROMPT_RE.match(line.strip()):
                fence["has_prompt"] = True
            if is_public:
                _check_public_line(rel_path, line_num, line, compiled, emit, True, False)
            continue

        trimmed = line.strip()
        step_m = STEP_RE.match(line)
        bullet_m = BULLET_RE.match(line)
        heading_m = HEADING_RE.match(line)
        table_row = bool(TABLE_ROW_RE.match(trimmed))

        if step_m:
            if step_count == 0:
                step_start = line_num
                step_reported = False
            step_count += 1
            in_step = True
            if step_count > max_steps and not step_reported:
                step_reported = True
                emit(
                    "error",
                    "H2",
                    "Major",
                    step_start,
                    f">{max_steps} top-level steps",
                    f"split into outcome groups of <={max_steps} steps",
                )
        elif (
            heading_m
            or HR_RE.match(trimmed)
            or (prev_blank and trimmed != "" and not line[:1].isspace())
        ):
            step_count = 0
            step_reported = False
            in_step = False

        if heading_m:
            flush_para()
            in_table = False
            _check_em_dashes(heading_m.group(2), max_em, emit, line_num)
            if len(heading_m.group(1)) == 1:
                h1_count += 1
                if h1_count == 1:
                    first_h1 = heading_m.group(2).strip()
                    first_h1_line = line_num
                else:
                    emit("error", "F1", "Minor", line_num, trimmed, "keep one H1 per page")
        elif table_row:
            flush_para()
            _check_em_dashes(line, max_em, emit, line_num)
            if not in_table:
                in_table = True
                next_line = lines[i + 1].strip() if i + 1 < len(lines) else ""
                if not TABLE_SEP_RE.match(next_line):
                    emit("error", "F14", "Minor", line_num, trimmed[:60], "add table header separator row")
        else:
            in_table = False
            if trimmed == "" or HR_RE.match(trimmed):
                flush_para()
            else:
                if step_m or bullet_m:
                    flush_para()
                if not para:
                    para_line = line_num
                para.append(line)
        prev_blank = trimmed == ""

        no_code = strip_code(line)
        ref_def = REF_DEF_RE.match(no_code)
        if ref_def and is_public and re.match(r"^https?://", ref_def.group(1), re.IGNORECASE):
            _check_moving_url(ref_def.group(1), compiled.moving_branches, emit, line_num)

        for match in IMAGE_RE.finditer(no_code):
            if not allow_images:
                emit("error", "F8", "Major", line_num, match.group(0), "remove image (P10 forbids images)")
            elif not match.group(1).strip():
                emit("error", "F8", "Major", line_num, match.group(0), "add descriptive alt text")

        for match in INLINE_LINK_RE.finditer(no_code):
            label_text = match.group(1).strip().lower()
            raw_target = match.group(2).strip()
            if raw_target.startswith("<") and raw_target.endswith(">"):
                raw_target = raw_target[1:-1]
            target = (raw_target.split() or [""])[0]
            if label_text in GENERIC_LINKS:
                emit("error", "F6", "Minor", line_num, match.group(0), "name target page/section")
            if not target or target.startswith(("mailto:", "tel:")):
                continue
            if re.match(r"^https?://", target, re.IGNORECASE):
                hit_g5 = is_public and _check_moving_url(
                    target, compiled.moving_branches, emit, line_num
                )
                if (
                    not hit_g5
                    and compiled.repo_url_prefix
                    and target.startswith(compiled.repo_url_prefix)
                ):
                    rest = target[len(compiled.repo_url_prefix) :]
                    is_tree = bool(TREE_LINK_RE.match(rest))
                    is_tag = bool(RELEASE_TAG_RE.search(rest))
                    has_token = compiled.token_re is not None and bool(
                        compiled.token_re.search(target)
                    )
                    if is_tree and not is_tag and not has_token:
                        emit(
                            "error",
                            "F7",
                            "Major",
                            line_num,
                            target,
                            "use relative path or P9 token for tree links",
                        )
                continue
            file_part, _, anchor = target.partition("#")
            target_rel = (
                snapshot.rel_from(rel_path, file_part) if file_part else rel_path
            )
            if target_rel is None or not snapshot.exists(target_rel):
                emit("error", "F7", "Major", line_num, target, f'broken relative link "{target}"')
            elif anchor and snapshot.is_file(target_rel) and target_rel.lower().endswith(".md"):
                slugs = get_slugs(target_rel)
                if slugs is not None and anchor.lower() not in slugs:
                    emit("error", "F7", "Major", line_num, target, f'broken anchor "#{anchor}"')

        prose_line = strip_quotes(strip_links(no_code))
        if not allow_contractions:
            for match in CONTRACTIONS_RE.finditer(prose_line):
                emit("error", "E5", "Minor", line_num, match.group(0), "expand contraction")
        if is_public:
            _check_public_line(rel_path, line_num, no_code, compiled, emit, False, bool(ref_def))
        if in_step and "?" in prose_line:
            emit(
                "error" if "D15" in strict else "audit",
                "D15",
                "Major",
                line_num,
                trimmed[:60],
                "do not write step as question",
            )

        for rule_id, sev, skip_ts, pat, fix in AUDIT_RULES:
            if skip_ts and is_time_stamped:
                continue
            kind = "error" if rule_id in strict else "audit"
            for match in pat.finditer(prose_line):
                emit(kind, rule_id, sev, line_num, match.group(0), fix)

        for avoided in compiled.avoided_terms:
            kind = "error" if "C1" in strict else "audit"
            for match in avoided.pattern.finditer(prose_line):
                emit(kind, "C1", "Major", line_num, match.group(0), f"use {avoided.prefer} per GLOSSARY.md")

    flush_para()
    if h1_count == 0:
        emit("error", "F1", "Minor", 1, "(missing H1)", "add single H1 heading")
    elif fm["present"] and fm["fields"].get("title") and first_h1 != fm["fields"]["title"]:
        emit(
            "error",
            "F1",
            "Minor",
            first_h1_line,
            first_h1 or "",
            f'match frontmatter title "{fm["fields"]["title"]}"',
        )
