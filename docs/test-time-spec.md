---
title: Test time — build-ready spec
summary: The build-ready spec for cutting the workspace test time for spec builds and CI, with its targets, workstreams, measurement protocol and agent test selection.
keywords:
  - verification
  - ci
  - agent-process
  - agent-tooling
---
# Test time — build-ready spec

**Status (2026-12-15).** **Built** (2026-12-16) on the integration branch `spec/310-test-time`: #312 makes `a1-slow-decision` deterministic; #313 diagnoses the optimised-dependencies crash and #323 fixes the rendered take's teardown; #314 commits the dependency profile and #317 builds dependencies without debug info; #315 profiles the Keiko walk and the preview case, with its proposals pending approval; #316 commits the nextest configuration and `quick` profile; #318 was measured and reverted; #319 updates the build tooling and sccache guidance; #320 adds the agent test-selection rule; #321 runs the workspace tests with nextest in CI; #324 splits a walk's `advance` run at a decision park. The decisions marked *decided 2026-12-15* come from the maintainer's requirements review held that day. [`docs/testing.md`](testing.md) stays the testing authority; §9 lists what this spec amends there. *(Amended 2026-12-16, with the build: at 8 test threads the full local run measured 305.8 s (median of two `nextest` summary times) against §10's 300 s target, and an app edit to a `quick` result measured 120.5 s against 120 s; both misses are small and inside §1's 20 % noise bound.)*

**The problem.** A full local run of the workspace tests takes 921 s, and the CI `check` job takes about 30 minutes. A spec build with three agents in parallel worktrees spends most of its time waiting on tests. Running dominates, not compiling: the cold build of every test binary is 177 s with rust-lld, a warm rebuild after an app edit is 22 s, but the run is 921 s.

**Where the time goes** (measured 2026-12-15, §1 protocol, `cargo test`, binaries prebuilt):

| Test binary | Time |
| --- | --- |
| `preview_gate` | 278 s |
| `keiko_gate` | 275 s |
| app lib tests | 91 s |
| `check_gate` | 63 s |
| `keiko_rules` | 43 s |
| `decision_matrix` | 30 s |
| everything else | about 141 s |

Single Keiko menu walks and gate tests take 60–180 s each, so the longest single test bounds any parallel run.

**Targets** (*decided 2026-12-15*):

- **Full local run:** at most 300 s under the §1 protocol, with every test green. Today 921 s.
- **Agent inner loop:** at most 120 s from a source edit to a result, for a ticket that touches neither the preview nor Keiko (§7).
- **CI:** the `check` job runs its tests with nextest in one job, at the same cadence and runner count (§8). Its wall time is reported before and after; no CI time target is set.

Done when §10's rules pass.

---

## 1. Measurement protocol

Every before/after figure in this program uses the same protocol, so two figures compare:

- An idle machine: no other `cargo`, `rustc` or `unmei-play` process runs during a measurement. Check before each run and discard a run that overlapped another build.
- The local pinning in force on 2026-12-15: cores 8–15 at below-normal priority, 8 build jobs, 8 test threads, rust-lld as the linker.
- A worktree with its own target directory, built before the timed run, so a timed run measures running only. A build figure is timed separately and says whether it is cold or warm.
- The workload is the CI test command, with the same `--skip each_mood_previews`.
- Each figure is the median of at least two runs. A difference under 20% is noise unless more runs settle it.

Each ticket's closing comment gives its before and after figures with the commands that produced them.

## 2. The `a1-slow-decision` boundary (W1)

*Decided 2026-12-15: diagnose, then fix.*

The Keiko case `a1-slow-decision` sets a 3 s `decision-slow` fault and then waits 1 s and 2 s before it expects `decision none`. It passes under `cargo test` and fails reproducibly under nextest and under optimised dependencies, with the decision still pending at 3.000 s. Both the fault and the waits use the take's virtual clock, so the failure is a question of which frame lands the answer at the exact boundary, not of wall time.

1. Find out whether the engine lands a slow decision when its delay has passed, by the spec's own wording ([Keiko spec](keiko-spec.md)).
2. If the engine is right, give the case a clear margin on both sides of the delay, so the "still pending" and the "landed" expectations each hold in every scheduler.
3. If the engine is wrong, write a failing test first, then fix the engine.

The same case also backs the menu-walk route-coverage test that flaked earlier; that test must pass after the fix.

## 3. Optimised dependencies (W2)

*Decided 2026-12-15: diagnose the crash first, then commit the profile that wins.*

Compiling dependencies at `opt-level = 3` cut the run from 921 s to 579 s (`keiko_gate` 275 s to 61 s) but made the cold build 604 s, and it exposed two failures that the default profile does not show:

- the walk test over every fixture pack crashed with `STATUS_ACCESS_VIOLATION`, twice when run alone;
- `keiko_fixtures` exited with `0xC0000005` after a wgpu "timed out while waiting on the last successful submission".

Release builds compile everything at opt-level 3, so this is first a release question.

1. **Release risk.** Run the Keiko gates and the walk test against a player built with the `release-assert` profile. If they crash there, the crash is a release defect: file it as its own issue and stop this workstream until it is fixed.
2. **Diagnose.** Find the cause of the access violation and the wgpu timeout under optimised dependencies, and fix it where it lives.
3. **Choose a level.** Measure the cold build and the run with dependencies at opt-level 1 and at opt-level 3, and with the workspace crates left at 0.
4. **Commit** the winning profile in the root `Cargo.toml`. The cold build rises, so §6's shared dependency cache and the staggered cold builds land with or before it.

The workspace crates keep opt-level 0 so a source edit still rebuilds fast.

## 4. Faster Keiko and preview cases (W3)

*Decided 2026-12-15: the harness may change; every case keeps its steps and assertions.*

`keiko_gate` and `preview_gate` start the player binary as a child process once per case. Each start initialises Bevy and wgpu and renders frames at the player's build profile.

1. **Profile first.** Measure one slow Keiko walk and one slow preview case: player starts per test, time to the first frame, frames rendered per case, and the share spent in rendering, settling and process start.
2. **Change the harness where the profile points.** Allowed: running several cases in one player start, rendering only the frames an expectation reads, stepping the virtual clock in larger steps where no expectation sits between them, and building the player used by the gates at a higher opt-level. Not allowed: dropping a case, an expectation or a fixture pack, or weakening an assertion.
3. **Prove coverage held.** Before and after the change, the same cases run and the same expectations are checked. A deliberately broken case still fails with the same message.

The profile decides which of the allowed changes are built. Each becomes its own ticket under this spec, filed after the profile with the maintainer's approval.

## 5. The test runner: nextest (W4)

*Decided 2026-12-15: nextest, no retries.*

cargo-nextest runs every test in its own process and schedules tests from all binaries in one pool. Measured: 753 s against 921 s, with the `a1-slow-decision` failure as the only difference (§2). The workspace has no doctests, so nextest's lack of doctest support costs nothing; a test that adds one must also add `cargo test --doc` to the gate.

- A committed nextest configuration holds the profiles: the default runs everything except the mood previews; a `quick` profile also leaves out the preview and Keiko gates (§7).
- No retries. A flaky test fails the run and stays visible.
- The long Keiko and preview tests are scheduled first, so they do not start last and bound the run.

## 6. Build changes (W5)

*Decided 2026-12-15: all four are in scope; each is kept only if its measurement shows a gain.*

1. **No debug info for dependencies.** Dependencies build with `debug = false`; the workspace crates keep line tables, so a panic still names its file and line. Measure the cold build, a warm rebuild and the target directory size.
2. **One integration-test binary per crate.** The app's and the engine's `tests/*.rs` files each become a module of one test binary per crate. Fixture folders stay where they are. A test that sets process-global state (an environment variable, a global logger, a panic hook, the working directory) keeps its own binary or proves it is safe in a shared one; `engine/tests/decision_safety.rs` and the app's session-log, panic-record and Monitor tests are the known candidates. Under nextest each test still runs in its own process, so the shared binary mainly saves links. Measure a warm rebuild after an app edit and after an engine edit.
3. **A shared dependency cache.** `docs/agents/tooling.md` documents an optional local sccache setup that shares built dependencies across worktrees, with the limits sccache has (it caches no workspace crate, binary or proc-macro). Nothing is committed to CI. Measure a new worktree's cold build with a warm cache.
4. **Staggered cold builds.** `docs/agents/tooling.md` tells a lead that starts several worktrees to run their cold builds one at a time. The same edit corrects the claim that copying a warm target directory avoids a cold build: on an idle machine the copy (114–178 s for 15 GB) takes about as long as the cold build, so the copy pays only when other builds slow a cold build down.

## 7. Agent test selection (W6)

*Decided 2026-12-15: skip the gates while iterating, full suite before hand-off.*

While an agent iterates on a ticket, it runs the `quick` nextest profile plus the focused tests for its change. The `quick` profile leaves out `preview_gate`, `keiko_gate`, `keiko_rules`, `keiko_fixtures` and the menu walks, and nothing else.

- **When the quick run is enough to iterate:** the change touches no file the left-out tests exercise: not the player's Keiko or preview modes, not a surface the walks reach, not a fixture pack and not the renderer. When in doubt, run the full suite.
- **Before hand-off:** the agent runs the full suite once, on the final commit, before it pushes for review or reports the ticket done. A quick run is never reported as the full suite.

[`docs/testing.md`](testing.md) owns the rule; the `unmei-verify` skill routes a change to the quick or the full run; [`docs/agents/testing.md`](agents/testing.md) points to both.

## 8. CI (W7)

*Decided 2026-12-15: nextest in the one `check` job; cadence and runner count unchanged.*

- The `check` job's test step runs the default nextest profile. Clippy and fmt are unchanged.
- `check.yml` is at 19,996 of 20,000 bytes. Free bytes first by moving step logic into a script, with no change to what the job checks.
- The job installs a pinned nextest version from its published binaries.
- The Vulkan loader race ([#261](https://github.com/SairaDev02/unmei-vn/issues/261)) must not come back. It was a race between threads of one process, guarded by an in-process lock around rendered builds. Under nextest each test has its own process and loader, so the race has no shared loader to hit; a rendered test that starts its own threads still goes through the lock.

## 9. Amendments to other pages

When this spec is built:

- [`docs/testing.md` § Validation](testing.md#validation): the standard gate's test command becomes the nextest command, and the agent test selection rule (§7) is added.
- [`docs/agents/tooling.md`](agents/tooling.md): the target-directory paragraph is corrected (§6.4), and the staggered builds and the shared cache are added.
- The `unmei-verify` skill: the quick and full runs (§7).

## 10. Done

- `a1-slow-decision` and the menu-walk route-coverage test pass under `cargo test` and under nextest, three runs in a row each.
- The opt-level crash is explained, any release defect has its own issue, and the committed dependency profile passes the full suite.
- The full local run, under the §1 protocol, is at most 300 s with every test green, and the before and after figures are recorded.
- An agent's quick loop is at most 120 s for an app edit, measured under §1.
- CI's `check` job runs nextest and is green, and its wall time before and after is recorded.
- Every build change in §6 that was kept has its measurement; one that showed no gain was reverted and says so.
- No case, expectation or fixture pack was dropped, and §4's broken-case check still fails.

## 11. Out of scope

- Nightly-only options: Cranelift, `-Zthreads`, `-Zshare-generics`.
- `bevy/dynamic_linking`: rust-lld already cut the link cost it would save.
- Splitting CI into parallel shards, and any change to CI cadence or runner count.
- Dropping or merging Keiko, preview or other test cases.
- The mood previews, which stay skipped in CI as today.
