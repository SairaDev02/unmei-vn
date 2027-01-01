---
title: Testing policy for the engine, CLI and player
summary: Which tests each crate needs, how to fake external dependencies, and the validation gates and shipped-path evidence completion requires.
keywords:
  - verification
  - ci
---
# Testing policy for the engine, CLI and player

This page is the test-selection authority for the workspace. It states what to test in `engine/`, `cli/` and `app/`, how to replace an external dependency, and which checks a change must pass before it is called done. It states no behavioral contract of its own: [the contract map](architecture.md#contract-map) names the page that owns each one.

## Purpose

Tests must protect meaningful Unmei behavior, contracts, and regressions. Prefer the smallest deterministic suite that distinguishes correct from incorrect behavior. Do not optimize for test count or coverage percentages.

## Test Selection

Before adding a test, identify the behavior it protects, a plausible failure it detects, and whether existing tests already cover that failure. Do not test every function, branch, or component mechanically.

Prefer independently established expected outcomes. Avoid tautologies, weak assertions, implementation mirroring, redundant cases, and tests that only confirm mocks or language guarantees.

## Engine (`engine/`)

Prioritize observable script execution, state transitions, choice routing, decision resolution, fallback behavior, serialization, and content-pack validation.

- Assert actual runner outcomes and state changes, not merely the presence of parsed commands or labels.
- Test invalid content against specific validation rules and actionable errors.
- Use synthetic packs for isolated failure cases and the demo pack for integration contracts.
- Do not duplicate parser, loader, and runner coverage unless each test protects a distinct failure boundary.
- Preserve compatibility tests when serialized representations are part of an established contract.

## CLI (`cli/`)

Prioritize command results, generated content validity, non-destructive editing, configuration precedence, and failure handling.

- Verify exit status, relevant output, resulting files, and error behavior.
- For dry runs, rejected candidates, and failed generations, verify that protected files remain unchanged.
- For accepted edits, verify the intended modification and preservation of unrelated content.
- Test retry limits and error classification as observable contracts, not incidental internal call sequences.
- Assert prompt or request contents only for required protocol fields, context, constraints, and documented output formats.
- Avoid duplicating equivalent tests at the helper and CLI levels without a distinct integration risk.

## Application (`app/`)

Prioritize player-visible behavior, gameplay progression, persistence, asynchronous decisions, input handling, and failure recovery.

- Use headless Bevy tests to exercise real systems and observable state transitions.
- Verify save/load fidelity, decision lifecycle, cancellation, fallback behavior, and absence of unintended side effects.
- Test UI navigation through input and resulting interaction state.
- Avoid asserting ECS internals, entity structure, component counts, or system execution order unless they constitute explicit contracts.
- Reserve exact dimensions, spacing, colors, typography, and hierarchy assertions for documented presentation requirements.
- Prefer representative UI state transitions over exhaustive permutations without distinct failure risks.
- Keep tests isolated from process-global logging and other shared state.

**Keiko is the player-level end-to-end layer above these tests.** It plays a pack through the real
player with real input messages and asserts what the player perceives, from outside the ECS
([Keiko spec §3–§5](keiko-spec.md#3-steps-k9k12)). It covers, on a pack's own cases: the surface and
the text after each step; offline decisions and their fallback posture; save slots and loads;
settings and credential degradation; the player's failure lines; declared fixtures and the fixed fault list; and
an exploration of every choice option and landing key within a budget. It cannot prove what its
windowless player does not do: rendering on a real GPU, that audio is heard, that physical input
arrives, or that a live model answered, which `--take --live` marks nondeterministic. The gate is
[`app/tests/keiko_gate.rs`](../app/tests/keiko_gate.rs) and the fixture-pack test
[`app/tests/keiko_fixtures.rs`](../app/tests/keiko_fixtures.rs), which runs every case in every pack
under `app/tests/keiko/`; both run inside the existing workspace test step. The gate's menu walks run
without drawing there. The walk that draws on the Settings, Gallery and Timeline surfaces, so the focus
check can see a focused control scrolled out of view, is its own workflow, `.github/workflows/drawn-menu-walk.yml`. It
walks the demo pack, and building a renderer for each drawn take makes it take tens of minutes, so it has a
90-minute limit of its own ([Keiko spec §14](keiko-spec.md#14-the-gate-and-the-docs-done-when)).

The check gate is [`app/tests/check_gate.rs`](../app/tests/check_gate.rs). It runs the built
`unmei-play` with `--check --format json` over the demo pack and over every fixture pack under
`app/tests/check/`, asserting each pack's exit code, error and warning counts, and findings in the
fixed order. One of its cases lends the reference plugin's own `ui/` folder to a copy of the demo
pack and asserts no layout rule fires, which is [UI plugins §9](ui-plugin-spec.md#9-layout-rules-r22)
rule 22 over all ten surfaces. It runs inside the same existing workspace test step, so `check.yml`
gains no job ([check and preview spec §11](check-preview-spec.md#11-the-gate-and-the-docs)).

The preview gate is [`app/tests/preview_gate.rs`](../app/tests/preview_gate.rs). It runs the built
`unmei-play` with `--preview` over the demo pack on the software rasterizer, asserting the usage
errors, each written frame's name and 1280×720 size, the reference finding for a line no park
produces, a pack that fails to load, a machine with no fallback adapter, and a rerun that overwrites
its own files only. A layout-only test judges the reference plugin's own trees — every one a state can mount, with
a legacy save beside the pack so the picker's state is reached — and asserts no rule fires. One
binary run over the demo pack also asserts §12's whole fixture slate, and
one over `app/tests/preview/sparse/` asserts that a state the pack cannot reach is a warning that
leaves the exit code at 0. A pack copied beside a legacy save previews the import dialog, and a pack
lent the `app/tests/preview/play-only/ui/` fixture plugin draws its own play frames while every other
frame matches the same pack previewed without a `ui/` (rule 18). The match is pixel for pixel, except that up to 16 pixels may differ by up to 2 levels per channel, because the software rasterizer can draw a text edge one level apart between two runs. It runs inside the same existing workspace test step, so `check.yml` gains
no job ([check and preview spec §11](check-preview-spec.md#11-the-gate-and-the-docs)).

The slice-3 moods' half of rule 26, `each_mood_previews_every_reachable_state`, renders all three
mood plugins' whole reachable slate, a legacy save beside each pack. Three full slates take minutes,
so it is its own workflow, `.github/workflows/mood-previews.yml`, with the trigger list of the drawn
menu walk; `check.yml`'s workspace step skips that test. The mood check (rule 26's other half) stays
in `app/tests/check_gate.rs`, and rule 27's coverage test, `app/tests/mood_coverage.rs`, loads the
three plugins and asserts their union draws every node kind, both gradient kinds, a shadow, a glow,
a shipped OFL font, an alternative numbering, a copy override, a loop and a rotation.

## External Dependencies

Use deterministic fakes and loopback HTTP servers for provider responses, timeouts, protocol errors, and retry scenarios.

- Mock external boundaries, not the behavior under test.
- Assert response handling and resulting state or files rather than mock calls alone.
- Keep live API tests separate, explicitly ignored by default, and credential-dependent.
- Do not require real API access for routine regression tests.
- Test actual integrations when simulation cannot establish the relevant contract.

## Test Design and Maintenance

- Choose normal, boundary, invalid, and recovery cases according to plausible risks, not a fixed quota.
- Reuse existing fixtures and helpers when they preserve readability.
- Do not create abstraction layers solely to support trivial tests.
- Preserve regression tests for previously confirmed defects.
- Preserve meaningful engine, CLI and Bevy integration coverage.
- Update assertions when requirements legitimately change; never weaken them solely to make tests pass.
- Remove redundant tests only when their distinct regression protection is demonstrably covered elsewhere.
- For important behavior, prefer independently expected regression cases and focused, bounded fault injection when safe. Mutation testing is not part of this policy: no campaign tooling is maintained, so demonstrate sensitivity with those cases rather than with a mutation score.
- Use a property test (`proptest`, a dev-dependency) for guarantees that must hold across a large input space whose risky combinations hand-picked cases cannot list, such as the CLI credential mask under any split of its output into writes. It adds to example tests and does not replace them: exact expected outputs stay in examples. Fix its seed and persist no regressions file, so the gate stays deterministic, and turn a failure it finds into a named example test.
- Where code shape warrants deeper probing on Medium or High risk work, apply the matching technique from [`docs/agents/harness.md`](agents/harness.md#2-hand-off-sensors-run-before-review--pr-ready--closure): state-machine/model-based `proptest` command sequences for stateful lifecycles, metamorphic properties where no single exact oracle exists, or seeded deterministic simulation testing (DST) for async timeout, retry, or recovery schedules, always pinning failing seeds as named regression cases.
- For High-risk core state machines and protocols (~5% to 15% of the codebase, such as save durability, decision lifecycle or transition ownership), selective formal verification via TLA+ (`tlc`) is supported locally alongside example and property tests. The committed bounded models live in [`formal/`](../formal): [`SaveSlotRecovery.tla`](../formal/SaveSlotRecovery.tla), [`DecisionLifecycle.tla`](../formal/DecisionLifecycle.tla) and [`SessionTransitionOwnership.tla`](../formal/SessionTransitionOwnership.tla). Run them from `formal/` with `tlc <Spec>.tla` (TLC requires the file's base name to match the module name, so a root-relative forward-slash path fails on Windows; TLC also writes a `states/` working directory in the current directory). Their code-level counterparts are the fixed-seed DST suites [`engine/tests/dst_save_and_decision.rs`](../engine/tests/dst_save_and_decision.rs) and [`app/tests/dst_session_decisions.rs`](../app/tests/dst_session_decisions.rs), which use fixed seeds, no wall-clock sleeps and no regressions files; pin any failing seed as a named regression case.

## Validation

Run focused local checks for changed behavior before pushing to avoid needless
CI reruns, then obtain the applicable workspace-gate results locally or through
the standard CI run. GitHub Actions remains the independent repository gate: automatic
Clippy and full workspace tests in `check.yml` are explicitly allowed at their
existing per-push/PR cadence. The `changes` job skips the `check` job when a push
or PR changes no Rust input: no `.rs` file, Cargo file, `rust-toolchain.toml`,
`.cargo/` path, path under `app/`, `engine/`, `cli/` or `examples/`, invariant
checker script or `check.yml`. A skipped `check` run counts as passing but
supplies no Clippy or workspace-test evidence. A PR that changes only other
workflows or documentation therefore has no Rust evidence to claim, and needs
none. The standard CI gate remains:

```sh
cargo fmt --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo nextest run --workspace --locked
```

`--locked` makes Clippy and the tests verify the committed `Cargo.lock`; a
stale lockfile fails the gate instead of being resolved and rewritten under it.
`cargo fmt --check` stays flag-free because it resolves no dependencies.

The workspace tests run under [`cargo-nextest`](https://nexte.st) with the
committed default profile in [`.config/nextest.toml`](../.config/nextest.toml):
one process per test, no retries, the mood previews excluded and the long Keiko
and preview tests scheduled first. Install `cargo-nextest` to run the command;
the `check` job installs a pinned release binary.

The repository-invariant checker, `python3 scripts/check-invariants.py`
([`CONTRIBUTING.md` § Local repository invariant checks](../CONTRIBUTING.md#local-repository-invariant-checks)),
runs in two jobs. The `actionlint` job, which compiles nothing, runs its
`--self-test` sensitivity proof and, on every branch and PR, the line-ending
rule and the license-sync rule between `deny.toml` and `packaging/about.toml`.
It runs the two tracked-path rules on pushes to `main` and PRs into it. The
`check` job runs only `--rules engine` before fmt: the engine's Bevy-free
dependency graph, resolved with `--locked`, so a stale lockfile fails the check
instead of being rewritten.

The `actionlint` job also runs the comment budget gate, `python3 scripts/no-new-comments.py`, and its logic
suite, `python3 scripts/test-comments.py`
([`docs/agents/comments.md` § Budget gate](agents/comments.md#budget-gate)).

The standalone [`ael` workflow](../.github/workflows/ael.yml) runs the pinned AEL compliance gate (`ael --no-daemon check --allow-spec-edit --strict`, plus `ael diff --fail-on-breaking` against the base revision when `.ael/kcl.mod` exists there) over files governed by [`.ael/`](../.ael/kcl.mod) (`engine/src/**`, `cli/src/**` and `app/src/**`; `packaging/**` and `scripts/**` stay ignored). Run `ael check` locally alongside the repository invariants (`docs/agents/harness.md` owns the fail-closed check rule).

The `boot` workflow (below) additionally exercises the shipped path; it runs on
demand, not on every push.

**Local execution policy.** Resource-intensive local verification
(instrumented coverage, slow builds, and diagnostics) should run in a clean, suitably provisioned WSL2 Linux-filesystem checkout,
subject to available memory and host stability. **Stop** rather than retry if
WSL2 memory exhaustion terminates the VM. Do not move heavy work back to hosted
CI without a separate decision. Observe memory,
CPU, and disk limits and stop resource-intensive work on instability. This does not
change the standard `check` CI gate or its cadence, nor does it waive selected
behavioral regressions, coverage work, or shipped-path observations.

**A slow machine.** The real-fallback test, [`app/tests/real_fallback.rs`](../app/tests/real_fallback.rs),
bounds each of its waits at 30 seconds. If those waits time out on your machine, set
`UNMEI_TEST_PATIENCE` to a whole number above 0, which multiplies each bound. For example,
`UNMEI_TEST_PATIENCE=3 cargo test --locked -p unmei-app --test real_fallback` gives each wait 90
seconds. The app's unit tests bound each async wait (`pump_until`, `play_to_end`) at 10 seconds
and scale it the same way. When the variable is unset, 0 or not a whole number, each wait keeps
its base bound. No other test reads it.

Use feature-enabled and ignored live tests only when relevant and their prerequisites are available.

Report which behavior was verified, which commands actually ran, their results, and any remaining untested risks. Never claim validation from code inspection alone.

### Agent test selection

While you iterate on an issue, run the `quick` nextest profile plus the focused tests your change touches:

```sh
NEXTEST_PROFILE=quick cargo nextest run --workspace --locked
```

The `quick` profile leaves out `preview_gate`, `keiko_gate`, `keiko_rules`, `keiko_fixtures` and the menu walks, and nothing else. That filter lives in the `quick` profile of [`.config/nextest.toml`](../.config/nextest.toml).

A `quick` run is enough while the change touches no file the left-out tests exercise: not the player's Keiko or preview modes, not a surface the walks reach, not a fixture pack and not the renderer. When in doubt, run the full suite.

Before hand-off, run the full suite once on the final commit, before you push for review or report the issue done. The full suite is the standard gate's workspace test command. A `quick` run is never reported as the full suite.

## Shipped Path

Ordinary headless harnesses install a narrower plugin set than the shipping binary. The shared-owner schedule gate below covers schedule construction, not renderer startup or launch sequencing. A green `cargo nextest run --workspace --locked` alone is not evidence that the app starts. The shipped path is backed by an automatic schedule test on every push and an on-demand real-boot workflow.

**Automatic — schedule construction.** `app/tests/shipping_schedule.rs` calls the production `unmei_app::composition::schedule_app` with the one app-lifetime dev-mode value on, then runs frames under `ScheduleBuildSettings { ambiguity_detection: LogLevel::Error }`. A cyclic schedule, or an app-owned unordered conflicting pair, fails the workspace suite (the class of defect a `PostUpdate` ownership-drain cycle belonged to). `WinitPlugin`/`RenderPlugin` are intentionally absent: such a cycle is caught while building the schedule, before anything renders. The few third-party ambiguities the app cannot order (bevy_kira_audio's shared `AudioOutput`, `bevy_ui`'s internal `PostLayout` accessibility trio) are accepted explicitly in `UnmeiPlugin`'s `configure_sets` calls, so the test stays sensitive to app-owned regressions.

**Production owner (2026-10-17).** The real binary calls `unmei_app::composition::shipping_app`; the external gate calls `schedule_app`. Both consume one private `DefaultPlugins`-derived selection/configuration owner in `app/src/composition.rs`, with a coverage-preserving headless delta, source-backed atlas support and update-only gate semantics. RuntimeConfig/log result precede logging; kira precedes the insertion-only startup hook and UnmeiPlugin. Existing ambiguity acceptances, presentation ownership, both audio integrations and CI cadence are unchanged. Delivery-revision commands, fault controls, startup/sink observations, native evidence, fresh Windows human-reviewed frames and explicit unverified residuals are recorded against the delivery revision; that record's acceptance status, not historical prototype closure, determines the native-evidence claim. [Shipping composition](runtime-hardening.md#shipping-composition--proof-gated-shared-owner) owns the design and its evidence history.

**Feasibility proven — historical record (2026-10-15).** The bounded feasibility handoff behind that conditional shared composition was recorded passing on a throwaway prototype branch: the shared `DefaultPlugins`-derived owner built strict three-frame schedules over the real demo pack, the ownership-drain cycle and a distinct app-owned unordered conflict each failed the strict gate when re-injected, and Windows sink/resource witnesses plus bounded debug and release-`--dev` shipping boots on Windows and Linux passed. At that point nothing was extracted: the authoritative list remained the then-curated `shipping_composition`, and **no prototype content was on the shipping branch**. Headless success still does not establish Monitor capture, file sinks, rendering or binary boot. Existing app ambiguity acceptances remained unchanged, including `PresentationSet`'s deliberate self-acceptance; no new suppression, weaker assertion or CI-frequency change was made.

**Native acceptance re-observed on the carried candidate (2026-10-17).** The carried candidate was re-run from scratch: debug and release-`--dev` bounded boots on native Windows and, under a **Linux-CI-only** amendment, native Linux in CI, each panic-free to the bound. The actual binary's rendered borderless fullscreen from the loaded setting, embedded-font resolution, real input path and both audio integrations were observed on Windows (real GPU) and in CI (llvmpipe), with the captured frames, CI log and instrumented reports preserved alongside the delivery record. Linux real-compositor geometry/input/font proof remains an explicit residual (the Windows frames were human-reviewed on the real GPU); this narrows the historical Windows/Linux claim to a revision-bound observation and does not authorize extraction.

**Bounded feasibility outcome — historical feasibility unmet (2026-10-17).** Under the evidence contract in force at that point, the carried candidate was reconciled against the handoff's witness contract at one revision. Schedule sensitivity, actual-binary startup/sink and native boot all passed on their executed scope, but the contract is not completely satisfied: the key-check channel value stays presence-only and the Linux affected rendered cells stay **unmet-by-CI** under the Linux-CI-only amendment, which that handoff says cannot coexist with a fully-proven feasibility. No candidate-2 contract failure was observed; because the evidence does not establish that both allowed designs fail, this is not no-change. **At that point no extraction handoff was published** and the binary and gate were unchanged. [Shipping composition](runtime-hardening.md#shipping-composition--proof-gated-shared-owner) owns the historical record.

**Evidence amendment (2026-10-17).** A revised composition acceptance bar replaced the one above, and [shipping composition](runtime-hardening.md#shipping-composition--proof-gated-shared-owner) records it: Windows retains real-GPU human-reviewed affected fullscreen/input/font acceptance; Linux requires native CI debug/release-`--dev` boot, functional checks and console/session-log diagnostics, with real-compositor fullscreen geometry, physical input and visible embedded-font rendering **accepted unverified residuals, never PASS**. Checker composition is observed installation/phase plus source-verified production `HttpKeyCheck` construction/insertion and independent existing checker-boundary behavior tests, not an invented actual-binary supplied-key/verdict observation. These explicit changes permit the separate production extraction; they do not waive fresh delivery-revision native, startup/sink, strict positive/negative schedule or workspace evidence. The earlier observations remain historical.

**On demand — real boot.** The `boot` workflow (`.github/workflows/boot.yml`) builds the shipping binary and runs it under `xvfb-run` for a bounded window over a temp copy of `examples/demo-pack`: once as the standard debug build, once as a `--dev` release launch, and once as a normal (non-`--dev`) release launch, asserting the process ran to the bound with no panic lines. It needs the Linux build dependencies plus `xvfb`, `xauth`, `libxkbcommon-x11-0`, `libgl1-mesa-dri` and `mesa-vulkan-drivers`. It runs on `workflow_dispatch`, or is called by the candidate coordinator at a candidate commit; there is no schedule and no per-push trigger: the optimized builds dominate the run (and a failing job cannot save the rust-cache).

The rendered `monitor_smoke` walk is deliberately not part of `boot.yml`: it stays the human rendered residual described below, where a person checks the walk on a real compositor and GPU. Its earlier CI red was not an anchor defect. The walk held its synthetic `PgUp` for two frames, so on CI's ~130 ms software-rendered frames the drawer's held-key repeat cadence added a second page **on the frame the walk measured**, while the walk read its reading position from the drawn rows — which only reflect the reader's state after the frame that synced them has ended. The recorded event was therefore one page stale. The walk now holds a paging key for exactly one frame, measures a step one frame after it applies, admits an arrival under the held anchor (checked in the retained history), and compares the drawn top-visible row against the reader's own stored anchor. It takes an emulated per-frame delay from `MONITOR_SMOKE_FRAME_MS`; it passes locally (Windows, real GPU) at the 1280x720 reference, at native fullscreen and at 150 ms and 400 ms per frame.

**Manual residual.** That boot renders on the software rasterizer. The human Monitor rendered walk over every surface (real GPU, screenshots) remains the manual rendered gate. When a change touches UI, layout or rendering and you want evidence the CI job cannot produce, run the affected example locally (`cargo run -p unmei-app --example monitor_smoke`) and record the command and its observed result in the report.

**Platform verification boundary.** [`docs/release-certification.md` § Platform support](release-certification.md#platform-support) owns what each release verifies per platform. Ubuntu 24.04 CI tests the authoring CLI and headless modes, and boots desktop play only under `Xvfb` and Mesa `llvmpipe`. Releases boot the Windows player archive on real desktop hardware and run Keiko on both OSes. `unmei-play` is not tested on macOS.

## Release certification

The [release-certification contract](release-certification.md) composes this policy's existing
evidence and adds no second test-selection policy. It binds an explicit published-`main` SHA to
integration checks, extracted-archive boots, Keiko release takes, the four Windows and Linux x64
archives, crate package evidence and manual maintainer authorization.

Under [Keiko replaces the human walks](release-certification.md#keiko-replaces-the-human-walks-decided-2026-11-17)
and [Platform support](release-certification.md#platform-support), Keiko takes on the extracted
archives supply functional evidence on both Windows x64 and Linux x64. Releases boot the extracted
Windows player archive on real desktop hardware and boot the Linux player archive in Ubuntu 24.04 CI
under `Xvfb` and Mesa `llvmpipe`. Full real-GPU walkthroughs, heard audio and physical input are
accepted unverified residuals on both OSes, never passes. Missing or unsuccessful required evidence
blocks certification. A successful agent report, headless schedule or machine-only candidate run
cannot replace artifact-bound acceptance or authorize publication. See the contract for staged crate
publication, partial-release handling, durable records, freshness and recovery.

## Acceptance Rule

A test is justified when it protects a distinct, relevant failure scenario at a suitable level of abstraction. If it cannot plausibly detect incorrect behavior or preserve a documented contract, do not add it.
