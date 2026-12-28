---
title: Deterministic harness for guides, sensors and worktrees
summary: Single entry point for Unmei pre-action guides, four-tier verification sensors, worktree resource rules and known gaps.
keywords:
  - agent-process
  - agent-tooling
  - verification
  - ci
---
# Deterministic harness

Top-level entry index for Unmei's pre-action Guides, post-action Sensors, worktree constraints, and Known Gaps. Existing pages under [`docs/agents/`](INDEX.md), [`docs/testing.md`](../testing.md), [`docs/architecture.md`](../architecture.md), and [`CONTRIBUTING.md`](../../CONTRIBUTING.md) stay authoritative; this page links to them without duplicating their rules.

## Guides (Pre-Action Steering)

- **Canonical instructions:** [`AGENTS.md`](../../AGENTS.md) ([`CLAUDE.md`](../../CLAUDE.md) points to `@AGENTS.md`). Contribution rules live in [`CONTRIBUTING.md`](../../CONTRIBUTING.md).
- **Domain & decisions:**
  - Glossary (shared domain terms only): [`GLOSSARY.md`](../../GLOSSARY.md) via [domain.md](domain.md)
  - Decisions & boundaries: [`.ael/`](../../.ael/kcl.mod) (`engine/`, `cli/`, and `app/` contracts), [`docs/adr/`](../adr/INDEX.md), and [`docs/architecture.md`](../architecture.md) (`engine/`, `cli/`, `app/` crate contracts)
- **Operating guides:**
  - Dependency docs: [documentation.md](documentation.md) (resolve exact versions and features from `Cargo.lock` and crate `Cargo.toml` before `docs.rs`)
  - Comment policy & budget: [comments.md](comments.md)
  - Failure recovery: [recovery.md](recovery.md)
  - Branches, scratch & closing: [branching.md](branching.md), [temp-files.md](temp-files.md), [closing-comment.md](closing-comment.md)
  - Tracker & labels: [issue-tracker.md](issue-tracker.md), [github.md](github.md), [triage-labels.md](triage-labels.md)
- **CodeGraph (local topology Guide):**
  - Status: `enabled` (`codegraph` v1.6.7; local `.codegraph/` index gitignored via [`.gitignore`](../../.gitignore))
  - Usage: Prefer `codegraph_explore` MCP (when registered) or CLI (`codegraph explore`, `codegraph callers <symbol>`, `codegraph callees <symbol>`, `codegraph impact <symbol>`, `codegraph affected`, `codegraph query "<search>"`, `codegraph status`, `codegraph sync`). Fall back gracefully to standard code search (`rg`/grep) in CI and unindexed worktrees. Skip competing knowledge-graph skills (`understand`, `understand-chat`, `understand-dashboard`) while CodeGraph is active.
- **AEL (architectural contract Guide):**
  - Status: `enabled (.ael/kcl.mod)` (`ael` v0.3.0; schema and CLI layer only, omitting bundled AEL skills so they do not compete with `saira-*`; contracts cover `engine/src/**`, `cli/src/**`, and `app/src/**`; `packaging/**` and `scripts/**` stay ignored)
  - Usage: Run `ael contract <file>` before editing governed files, `ael map` / `ael inspect <id>` / `ael history <id>` to inspect contracts and decisions, `ael doc` for offline KCL schema reference, and `ael scan` when expanding coverage to new crates.
  - Caveats: Prefer `impl.file` and concrete non-macro `impl.symbol` bindings (avoid inline `// @ael-label` comments unless [`scripts/no-new-comments.py`](../../scripts/no-new-comments.py) exempts them); component `owns` globs carry the rest of the public symbol coverage. Keep [`scripts/check-invariants.py`](../../scripts/check-invariants.py) (`--rules engine`) active alongside `ael check` because Tree-sitter does not verify transitive `Cargo.toml` feature graphs.

## Sensors (Post-Action Verification)

### 1. Inner-Loop Sensors (Run While Iterating)

- **Formatter:** `cargo fmt --all -- --check` (run before the file-size gate when Rust files change).
- **Structural file-size gate (runs after formatter):**
  - Limit: `<= 20,000` LF-normalized UTF-8 bytes (`5,000` tokens; stricter existing repo cap adopted verbatim)
  - Mode: baseline-ratchet ceiling via [`scripts/source-size-exceptions.json`](../../scripts/source-size-exceptions.json) (maintainer-authorized ceiling per exception; no duplicate `.harness/file-size-baseline.json`)
  - Included source globs: staged or changed authored production files across `engine/src/**/*.rs`, `cli/src/**/*.rs`, `app/src/**/*.rs`, `scripts/*.py`, and other non-exempt tracked files
  - Excluded globs: tests (`tests/`, `test/`, `__tests__/`, `testing/`, `tests.rs`, `test_*.py`, `*_test.rs`, `*_tests.rs`, `*.test.*`, `*.spec.*`), docs (`doc/`, `docs/`, `documentation/`, `.md`/`.mdx`/`.rst`/`.adoc`/`.asciidoc`/`.txt`, root docs), lockfiles (`Cargo.lock`, `*.lock`), generated/vendored trees (`generated/`, `__generated__/`, `vendor/`, `third_party/`, `snapshots/`), `cli/tests/fixtures/**`, generated source suffixes, and binary assets (exact rules in [`scripts/check-staged-token-limit.py`](../../scripts/check-staged-token-limit.py))
  - Command: `python3 scripts/check-staged-token-limit.py` (staged) or `python3 scripts/check-staged-token-limit.py --base origin/main` (branch range); whole-tree audit: `python3 scripts/audit-source-size.py`
- **Lint & typecheck:**
  - `cargo clippy --locked --workspace --all-targets -- -D warnings`
  - `cargo clippy --locked -p unmei-engine --all-targets -- -D warnings` (engine default-feature check)
  - Local workflow & script parity: `actionlint -color -pyflakes=`, `ruff check --no-cache --isolated --select E4,E7,E9,F scripts/`, `shellcheck -s sh .githooks/pre-commit`
- **Pre-commit generators / ratchets:**
  - Local Git hook enabled via `git config core.hooksPath .githooks`
  - Docs structure & index: `python3 scripts/docs.py generate`, `python3 scripts/docs.py check` (or `--staged`), `python3 scripts/check-docs.py structure`
  - Comment budget gate (ADR 0016): `python3 scripts/no-new-comments.py` against the sharded `.comment-baseline/` baseline
  - Repository invariants: `python3 scripts/check-invariants.py` (`engine`, `eol`, `licenses`, `paths`) and `python3 scripts/check-invariants.py --self-test`
  - Environment doctor: `python3 scripts/doctor.py`
- **Quick tests:**
  - `NEXTEST_PROFILE=quick cargo nextest run --workspace --locked` (defined in [`.config/nextest.toml`](../../.config/nextest.toml); skips `preview_gate`, `keiko_gate`, `keiko_rules`, `keiko_fixtures`, menu walks, and `each_mood_previews`)
  - Focused crate checks routed by [testing.md](testing.md) and [`.agents/skills/unmei-verify/SKILL.md`](../../.agents/skills/unmei-verify/SKILL.md) (`cargo test --locked -p unmei-engine`, `-p unmei`, `-p unmei-app`)

### 2. Hand-Off Sensors (Run Before Review / PR-Ready / Closure)

- **Full local test suite:** `cargo nextest run --workspace --locked` (default profile in [`.config/nextest.toml`](../../.config/nextest.toml), excludes `each_mood_previews`; set `UNMEI_TEST_PATIENCE=<n>` on slow hosts for `real_fallback` and async waits)
- **Layer 2 (PBT / State-Machine / Metamorphic / Seeded DST):**
  - *Standard PBT:* `proptest` (`1.12.0` dev-dependency in `engine` and `cli`) with fixed deterministic seeds and no persisted regressions file ([`docs/testing.md` § Test Design and Maintenance](../testing.md#test-design-and-maintenance)) for parsers, codecs, and masks.
  - *State-Machine / Model-Based PBT:* `proptest` random command sequences checked against a simple reference model for stateful lifecycles (`ScriptRunner`, save slots, settings, read log).
  - *Metamorphic Testing:* Input-perturbation relations where no exact oracle exists (scoring, filtering, layout invariance).
  - *Seeded DST:* Deterministic clock, seeded RNG, and fault schedules for async Decisions timeouts, retries, and persistence recovery; always pin failing seeds as named regression cases. Committed fixed-seed suites: [`engine/tests/dst_save_and_decision.rs`](../../engine/tests/dst_save_and_decision.rs) (four save slots plus injected disk faults, `ScriptRunner` steps, and `resolve_or_fallback` faults checked against a reference model) and [`app/tests/dst_session_decisions.rs`](../../app/tests/dst_session_decisions.rs) (headless app interleavings of decision resolution, overlay open/close, Menu and DevShortcut loads, scene restarts, and autosave-on-model-answer-only). Both use fixed seeds, no wall-clock sleeps, and create no `proptest-regressions/` files.
- **Schedule / E2E / software-rasterizer gates:**
  - Production schedule ambiguity gate: `cargo test --locked -p unmei-app --test shipping_schedule`
  - Headless player E2E & check gates: `app/tests/keiko_gate.rs`, `app/tests/keiko_fixtures.rs`, `app/tests/check_gate.rs` (included in full nextest run)
  - Software-rasterizer preview gate: `app/tests/preview_gate.rs` (pixel tolerance: up to 16 pixels may differ by up to 2 levels per channel across software-rasterizer runs; see [`docs/testing.md`](../testing.md))
- **AEL compliance check (fail-closed):** `ael check` (and `ael check --strict` when verifying clean pins). Because `.ael/kcl.mod` is committed, downstream `saira-*` skills report `BLOCKED` if the `ael` binary is missing rather than skipping the check.
- **Dependency policy parity (local & CI):** `cargo-deny --locked check advisories licenses sources` (pinned v0.20.2 matching [`.github/workflows/deny.yml`](../../.github/workflows/deny.yml))
- **Layer 3 (Diff-scoped mutation OR sensitivity `--self-test` opt-out):**
  - Policy: `sensitivity-self-test` (mutation testing is explicitly excluded per [`docs/testing.md` § Test Design and Maintenance](../testing.md#test-design-and-maintenance); sensitivity is proven via fault injection, strict schedule-ambiguity checks, and `--self-test` suites)
  - Command: `python3 scripts/check-invariants.py --self-test`, `python3 scripts/doctor.py --self-test`, `python3 scripts/test-staged-token-limit.py`, `python3 scripts/test-audit-source-size.py`, `python3 scripts/test-comments.py`, `python3 scripts/test-check-docs.py`
- **Layer 4 (Selective formal verification, High-risk core only):**
  - Tooling: TLA+ (`tlc` shim invoking `tla2tools.jar` v1.8.0 on local Java 25 JRE; native on Windows without WSL2). Kept as a local Hand-Off sensor; there is no CI workflow for it.
  - Scope: High-risk core state machines and protocols (~5% to 15% of repo: save-slot durability/recovery, decision lifecycle, menu/live-session ownership transitions), paired with black-box holdout scenarios in `saira-close-spec`.
  - Committed bounded models: [`formal/SaveSlotRecovery.tla`](../../formal/SaveSlotRecovery.tla), [`formal/DecisionLifecycle.tla`](../../formal/DecisionLifecycle.tla), and [`formal/SessionTransitionOwnership.tla`](../../formal/SessionTransitionOwnership.tla), each with a `.cfg` invariant list.
  - Command: from `formal/`, run `tlc SaveSlotRecovery.tla`, `tlc DecisionLifecycle.tla`, and `tlc SessionTransitionOwnership.tla` (each finishes with 0 errors, 0 invariant violations, and 0 deadlocks, about 4 s total). TLC requires the file's base name to match the module name, so on Windows a root-relative forward-slash path (`tlc formal/<Spec>.tla`) fails its path check; run from `formal/`, pass an absolute path, or use a backslash relative path from the root. TLC writes its `states/` working directory in the current directory; remove it after a local run.

### 3. CI-Only Sensors

- **Workflows:**
  - [`.github/workflows/check.yml`](../../.github/workflows/check.yml): `actionlint` (`actionlint` + `ruff` + `shellcheck` + Python gate logic suites + docs + invariants + comment budget + source size) and `check` (`fmt`, `clippy`, `cargo nextest run --workspace --locked`)
  - [`.github/workflows/ael.yml`](../../.github/workflows/ael.yml): pinned `ael` v0.3.0 (`ael --no-daemon check --allow-spec-edit --strict` plus `ael diff --fail-on-breaking` against base when `.ael/kcl.mod` exists there)
  - [`.github/workflows/pr-title.yml`](../../.github/workflows/pr-title.yml): Conventional Commit PR title check
  - [`.github/workflows/deny.yml`](../../.github/workflows/deny.yml): `cargo-deny` license, advisory, and ban checks
  - [`.github/workflows/drawn-menu-walk.yml`](../../.github/workflows/drawn-menu-walk.yml): 90-minute drawn focus walk across Settings, Gallery, and Timeline
  - [`.github/workflows/mood-previews.yml`](../../.github/workflows/mood-previews.yml): `each_mood_previews_every_reachable_state` across all three mood plugins
  - [`.github/workflows/boot.yml`](../../.github/workflows/boot.yml): on-demand real-binary boot under `xvfb-run` and Mesa `llvmpipe`
  - [`.github/workflows/coverage.yml`](../../.github/workflows/coverage.yml): candidate `cargo-llvm-cov` slot (plus `candidate.yml`, `publish.yml`, `release.yml`)
- **Non-code PR skips:** `check.yml`'s `changes` job skips the Rust `fmt, clippy, test` job when no Rust input changes; `actionlint`, docs, comment, size, and invariant checks still run. Mark code test counts and `oracle-sha` as `N/A (non-code change)` on doc-only or non-`check.yml` workflow changes.

### 4. Manual / Accepted Unverified Residuals

- Real-GPU rendering and layout inspection (`cargo run -p unmei-app --example monitor_smoke` and `monitor_acceptance`; see [`docs/testing.md` § Shipped Path](../testing.md#shipped-path)).
- Heard audio output and physical input delivery on desktop hardware.
- Real Linux desktop compositors (Ubuntu 24.04 CI boots only under `Xvfb` and Mesa `llvmpipe`).
- Live NanoGPT API calls (`--take --live` and ignored credential-dependent tests).
- macOS desktop play (`unmei-play` is not tested on macOS).
- Report every applicable item above as an **Accepted Unverified Residual**, never `PASS`.

## Worktree Bootstrap and Resource Constraints

Authoritative worktree and build rules live in [tooling.md](tooling.md) and [branching.md](branching.md):

- **Bootstrap command:** `none` (Rust toolchain pinned in `rust-toolchain.toml`; verify with `python3 scripts/doctor.py`)
- **`parallel_worktrees`:** `true`
- **`max_parallel_worktrees`:** `2` (heavy Bevy workspace; ~15 GB cold `target/` per worktree)
- **`serialize_cold_builds`:** `true` (run new worktree cold builds one at a time to avoid Windows CPU/disk contention)
- **`never_share_build_dir`:** `true` (never share `CARGO_TARGET_DIR` across worktrees; shared layouts risk linking another worktree's crate)
- **Local-only excluded toolchain files (`.git/info/exclude`):** `.cargo/` (local `.cargo/config.toml` sets `jobs = 8`, `.cargo/ecore-rustc.exe`, `RUST_TEST_THREADS = "8"`, `rust-lld.exe`), `.scratch/`, `.claude/`, `.claude/worktrees/`, `.evidence/`, plus optional local `sccache` configuration documented in [tooling.md](tooling.md)
- **Worktree `.codegraph/` handling:** Run `codegraph sync` when fast, or fall back gracefully to standard code search (`rg`/grep) in unindexed worktrees and CI
- **Protected retained paths (never delete during cleanup):** `.evidence/` ([temp-files.md § Cited evidence](temp-files.md#cited-evidence))

## Known Gaps (Backlog for `saira-retro`)

None open. The harness backlog closed: `.ael/` covers `engine/`, `cli/`, and `app/`; `.comment-baseline/` is sharded with no source-size exception; `formal/` holds the Layer 4 models and the seeded DST suites are committed. Add future retro items here.
