---
title: Tool obligations, supported fallbacks and delegation
summary: Which kind of tool supplies each obligation, the supported fallback when it is unavailable, and the question, task-list, delegation and worktree build rules.
keywords:
  - agent-tooling
  - agent-process
---
# Tooling: obligations and fallbacks

Read this page when a task depends on a tool, when you ask the person you work for a set of questions, when you track a multi-step task or when you delegate work. It separates the **obligation** from the **tool**. A tool is one way to supply the evidence, not the evidence itself. Use the tool when your runtime has it. When it does not, use the fallback below. If no fallback supplies the required evidence, report the blocker and do not declare success.

Testing, comment, domain and recovery rules live on their own pages. This page does not restate them.

## Obligations and their fallbacks

| Obligation | Tool, where the runtime has one | Fallback |
| --- | --- | --- |
| A round of questions the person answers | a structured question tool | Ask the same questions in conversation, with your recommendation for each. |
| A task list for multi-step work | the runtime's task tracker | Keep the same items and status changes in your replies. |
| Delegating an independent part of the work | a subagent tool | Do the work yourself. Say which you did. |
| Codebase topology, callers, and blast-radius lookup | CodeGraph (`codegraph` CLI or `codegraph_explore` MCP) | Fall back gracefully to standard code search (`rg`/grep) in CI and unindexed worktrees. Skip competing knowledge-graph skills (`understand*`) while CodeGraph is active. |
| Checking `.ael/` architectural contracts and pins | `ael` CLI (`ael contract <file>`, `ael check`) | **No fallback (fail-closed):** when `.ael/kcl.mod` governs the edited files and `ael` is missing, report `BLOCKED` instead of skipping the check. |
| Checking `LANGUAGE.md` `P1` reader-facing docs | `python3 scripts/check-language.py` (and `--audit`) | **No fallback (fail-closed):** when `LANGUAGE.md` or any `P1` doc changes, run the deterministic `P3` sensor rather than skipping mechanical checks. |
| Evidence that the player renders or responds correctly | the player itself | [`docs/testing.md` § Shipped Path](../testing.md#shipped-path) owns this evidence. |

A missing tool never relaxes a validation or safety requirement. Missing rendered, interaction or external-API evidence stays a named blocker. The `gh` CLI and `ael` (on `.ael/`-governed files) have no supported substitute: without them, report the blocker instead of improvising another route.

Unmei ships a native Bevy player, so a browser driver proves nothing about it.

## Questions

Put each decision as one question, with your recommended option first and a reason for it. Ask a batch of related questions together, not one at a time. Without a question tool, ask the same questions in conversation.

## Task list

- Keep a task list on multi-step work. A one-step edit skips it.
- Write one item per outcome you can call done, such as "the workspace tests pass", not one per activity, such as "explore the loader".
- Mark an item in progress when you start it, and done the moment its outcome holds, not in a batch at the end.
- Give a task you discover mid-work its own item. Delete an item that stops mattering.

## Delegation

Delegate when the work splits into independent parts, such as parallel reads, a research question or an isolated review, or when a step needs a context of its own. Work that runs in one pass stays with you.

Make the delegated task self-contained. Name the outcome, the constraints and where the result goes, because the delegate cannot see your conversation. Give a delegate that only checks or researches a read-only tool set, so it reports findings instead of patching what it checks.

Give each worktree its own cargo target directory, even when its builds never overlap another's. Worktrees of this repository share a layout, so in a shared directory one worktree's build can link a workspace crate compiled from another worktree's source. Tests then fail against code you never wrote.

A new worktree's first build is a **cold build**. Copying a warm target directory does not avoid one: on an idle machine the 15 GB copy takes 114–178 s, about as long as the cold build itself, so it pays only when other builds slow a cold build down. A lead that starts several worktrees runs their cold builds one at a time, so that no cold build slows another.

Read the delegate's report and inspect the artifacts it points to before you trust it. A delegate's completion is not verification. Report the delegation, and the verification you performed, in your end-of-task report ([closing-comment.md § The reply report](closing-comment.md#the-reply-report)).

### Optional: share dependency builds across worktrees with sccache

A local [sccache](https://github.com/mozilla/sccache) server caches compiled dependency crates in one cache directory that every worktree reads. A new worktree then reuses the dependencies and compiles only its own targets. It is optional and local: nothing is committed and CI does not change.

Measured on this machine (Windows, 8 build jobs, cores 8–15 below normal priority, rust-lld, `cargo test --locked --workspace --no-run` in a worktree with no `target/`): a cold build without the cache took 209 s and 227 s (median 218 s); with a warm cache it took 127 s and 135 s (median 131 s), with 410 of 412 compilation requests served from the cache (99.5 %, `sccache --show-stats`). The cache took about 640 MiB.

Setup, once per machine and cache directory:

1. Put a published prebuilt sccache release binary on `PATH`, or name its full path. No sccache file belongs in the repository.
2. Point `SCCACHE_DIR` at a cache directory outside the repository, and `SCCACHE_BASEDIRS` at the clone root, the directory every worktree path starts with. Without `SCCACHE_BASEDIRS` a new worktree hit only 74 % of the requests and its cold build took 238–286 s, slower than no cache at all, because sccache hashes absolute paths.
3. Start the server under the same CPU limits the local rustc wrapper applies, before the first build: `start "" /b /wait /belownormal /affinity FF00 sccache.exe --start-server` in `cmd`, plus the environment above.
4. Run the build with `RUSTC_WRAPPER=sccache` (full path) in that environment. `RUSTC_WRAPPER` replaces the `build.rustc-wrapper` of the local `.cargo/config.toml`.
5. `sccache --show-stats` reports hits and misses; `sccache --stop-server` stops the server, which also exits after 10 minutes idle.

Limits:

- **Nothing of the workspace is cached.** sccache caches no workspace crate, no binary and no proc-macro crate. Here 139 of 415 rustc calls were not cacheable (58 incremental workspace-crate compilations, 44 binaries, 32 proc-macros, 5 other), so those still compile in every worktree; only dependency compiles are shared.
- **One server serves a cache directory.** Every worktree that names the same `SCCACHE_DIR` uses that one server, and a second server fails to start while one listens (`Address in use`; the default port is 127.0.0.1:4226, and `SCCACHE_SERVER_PORT` changes it).
- **The server's rustc children do not inherit a rustc wrapper's CPU limits.** They inherit the limits of the server process instead. Because `RUSTC_WRAPPER` replaces the `.cargo/config.toml` wrapper, a server started without those CPU limits runs rustc at normal priority on every core. Check with `Get-Process sccache | Select-Object PriorityClass, ProcessorAffinity`: below-normal priority and `FF00` when the server started under the limits.
- **A hit comes from the worktree that filled the cache.** A dependency compiled in another worktree keeps that worktree's paths in its debug info and panic messages unless `--remap-path-prefix` maps them away.
