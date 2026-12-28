---
title: Architecture — crate boundaries, data flow and the contract map
summary: Find which crate owns a change, follow the two data flows and look up each contract and the pages that present it.
keywords:
  - content-pack
  - pack-validation
  - authoring-cli
  - presentation-surface
  - ownership
  - ci
---

# Architecture — crate boundaries, data flow and the contract map

This page routes you to the code you are about to change. It shows which crate owns what, how a pack reaches the screen, how a command reaches a file and where each contract lives. It states no contract of its own, except the roles, names and boundaries of the three crates in [Crate boundaries and invariants](#crate-boundaries-and-invariants). Terms such as content pack, Decisions, decision point and Notice are defined in [`GLOSSARY.md`](../GLOSSARY.md).

## Crate boundaries and invariants

The root [`Cargo.toml`](../Cargo.toml) lists three workspace members: `engine`, `cli` and `app`. The player and the CLI both build on the engine. The engine builds on no other member. This section owns each crate's role, package name, binary name and boundary. Other pages link here instead of restating them. *(Amended 2026-12-12, with the UI plugin build's close-out: the engine's plugin module, the player's renderer and `--export-ui` are named below, per [UI plugin spec §14](ui-plugin-spec.md#14-amendments).)* *(Amended 2026-12-13: the engine's authoring-profile module, the plugin-folder reader it shares with the `ui/` folder, the speaker match and the `regex` dependency are named below, per [authoring profile spec §10](authoring-profile-spec.md#10-amendments).)* *(Amended 2026-12-19, with the stage plugin build: the engine's stage module and the player's stage renderer are named below, and the contract map adds the stage format reference, per [stage plugin spec §15](stage-plugin-spec.md#15-amendments).)*

*(Amended 2026-12-19, with the language-pack engine build: the engine's language-pack module is named below, per [language-pack spec §13](language-pack-spec.md#13-amendments).)*

### `engine/` — package `unmei-engine`, no binary

- **Role.** The shared content core. It provides:
  - pack loading and whole-pack validation ([`engine/src/pack/mod.rs`](../engine/src/pack/mod.rs), [`engine/src/pack/validate.rs`](../engine/src/pack/validate.rs));
  - the `.unmei` parser;
  - the headless script runner ([`engine/src/runner/mod.rs`](../engine/src/runner/mod.rs));
  - save and load ([`engine/src/save/mod.rs`](../engine/src/save/mod.rs));
  - the read log;
  - the Decisions wire layer (`engine/src/decision/`);
  - the Keiko case parser and its static checks ([`engine/src/keiko/`](../engine/src/keiko/)), which stay free of Bevy so the player's Keiko modes and a later pack check run the same case rules ([Keiko spec §2, §11](keiko-spec.md#11-check-and-packaging));
  - the UI plugin format and every rule that needs no layout, which keeps the check and the boot accepting exactly the same plugin: structure, references, slots and copy keys, versions, confinement, caps and font licences ([`engine/src/ui/`](../engine/src/ui/), [UI plugin spec §11](ui-plugin-spec.md#11-the-renderer-and-the-reference-plugin-r16r20-r24-g6));
  - the stage plugin format and every static rule: the optional `stage/` folder, `stage.ron`'s version, the five positions and `auto` arrangement, `npcs`, `backgrounds`, `looks`, `focus`, `tracks`, `transitions`, `effects`, `ambients`, idle loops, caps and the `stage.*` rule ids, all Bevy-free so the check and the boot accept exactly the same plugin ([`engine/src/stage/`](../engine/src/stage/), [stage plugin spec §13](stage-plugin-spec.md#13-rule-ids));
  - the language-pack format and every static rule: the optional `lang/` folder, `lang/<tag>/lang.ron` and `lang/<tag>/scenes/<scene_id>.ron`, tag and folder validation, speakers, scoped `String` state values, copy overrides, `{var}` placeholders, confinement, caps, per-language completeness and stale entries, all Bevy-free so `--check` and later player code read the same languages ([`engine/src/lang/`](../engine/src/lang/), [language-pack spec §1–§4, §8–§9](language-pack-spec.md#1-source-language-tags-and-the-folder-f1-f2-f3-l3-l6));
  - the pack's authoring profile: the optional `author/` folder, the style guide and the voices a draft sends, and the lint rules the check reports, all of it Bevy-free so `unmei author draft` and `unmei-play --check` judge a rule the same way ([`engine/src/author/`](../engine/src/author/), [authoring profile spec §4](authoring-profile-spec.md#4-where-the-profile-is-read-a3-a6));
  - the file rules a pack's plugin folders share, so the `ui/`, `stage/` and `author/` folders have one confinement check, one cap check and one RON reader ([`engine/src/plugin_folder/`](../engine/src/plugin_folder/));
  - the speaker match that resolves a say-line's speaker and a voice's key to one speaker ([`engine/src/content/speaker.rs`](../engine/src/content/speaker.rs), [authoring profile spec §2](authoring-profile-spec.md#2-the-style-guide-and-voices-a2)).
- **No binary.** The manifest declares no `[[bin]]`, so the crate ships no executable ([`engine/Cargo.toml`](../engine/Cargo.toml)).
- **Boundary: stays free of Bevy and of rendering, windowing and audio.** The CLI is a terminal program, and the player and the CLI must run the same pack rules. So Bevy, rendering, windowing and audio code cannot leak into the crate that carries those rules ([`engine/src/lib.rs`](../engine/src/lib.rs)).
- **Enforcement.** CI checks the boundary before `fmt`, Clippy and the tests. The `check` job in [`.github/workflows/check.yml`](../.github/workflows/check.yml) runs [`scripts/check-invariants.py`](../scripts/check-invariants.py). The script rejects any Bevy package in the engine's resolved dependency graph, in every feature and target selection. To run it locally, follow [`CONTRIBUTING.md` § Local repository invariant checks](../CONTRIBUTING.md#local-repository-invariant-checks). Both CI ([`.github/workflows/ael.yml`](../.github/workflows/ael.yml)) and local runs also enforce the AEL contracts in [`.ael/`](../.ael/kcl.mod) (`ael check`) — [`.ael/engine.k`](../.ael/engine.k), [`.ael/cli.k`](../.ael/cli.k) and [`.ael/app.k`](../.ael/app.k) — for crate ownership, direct Bevy import prohibitions and pinned core invariants.
- **Feature `network`.** It is off by default. It adds the NanoGPT Decisions client ([`engine/Cargo.toml`](../engine/Cargo.toml)). The player enables it ([`app/Cargo.toml`](../app/Cargo.toml)); the CLI does not, because it drives its own authoring provider client ([`cli/Cargo.toml`](../cli/Cargo.toml)).
- **Dependency `regex`.** A `pattern` lint rule compiles with the `regex` crate, so the crate is a direct dependency of the engine and not of a feature. Its matching is linear in the text, so no pattern can hang the check ([`engine/Cargo.toml`](../engine/Cargo.toml), [authoring profile spec §3](authoring-profile-spec.md#3-lint-rules-a5)).

### `cli/` — package `unmei`, binary `unmei`

- **Role.** The authoring CLI. `unmei author npc` generates a decision config, and `unmei author draft` drafts scene prose. Each command validates the result and splices it into one file of a pack ([`cli/src/main.rs`](../cli/src/main.rs), [`cli/src/runner.rs`](../cli/src/runner.rs)). The package name and the binary name are both `unmei` ([`cli/Cargo.toml`](../cli/Cargo.toml)).
- **Boundary: its library half is an internal implementation detail.** The modules live in a library so the binary's tests can drive them directly. Nothing there is a supported API, and the project can rename, change or remove any item in a patch release, with no stability promise ([`cli/src/lib.rs`](../cli/src/lib.rs)).

### `app/` — package `unmei-app`, binary `unmei-play`

- **Role.** The Bevy player. It owns windowing, rendering, audio, input, presentation and the Decisions calls it starts at a decision point ([`app/src/composition.rs`](../app/src/composition.rs), [`app/src/presentation.rs`](../app/src/presentation.rs)). The package is `unmei-app` and the binary is `unmei-play` ([`app/Cargo.toml`](../app/Cargo.toml)).
- **Boundary: unpublished.** `app/Cargo.toml` sets `publish = false`, so Cargo refuses to publish the player to crates.io. The engine and the CLI carry no such flag.
- **Library.** The crate also exposes a library, `unmei_app`. The shipping-schedule test ([`app/tests/shipping_schedule.rs`](../app/tests/shipping_schedule.rs)) uses it to build the production schedule without a window.
- **Keiko.** `unmei-play` hosts the Keiko modes `--take`, `--step`, `--observe` and `--explore` ([Keiko spec §1](keiko-spec.md#1-commands-k3-k27)). A mode never creates a window: each runs on the third composition, `keiko_app`, which builds a take's app from a sandbox copy of the pack ([§ 4.1](keiko-spec.md#41-the-keiko-composition), [`app/src/composition.rs`](../app/src/composition.rs)). A `take::Session` keeps one app per mode and resets its world to each case's start between cases ([`app/src/keiko/take/session.rs`](../app/src/keiko/take/session.rs)). New player state, whether a resource or a kind of entity, goes in the `RESOURCES` or `ENTITY_KINDS` list in [`session/reset.rs`](../app/src/keiko/take/session/reset.rs), either reset or kept with a reason. Until it does, `every_resource_and_entity_kind_in_a_player_start_is_listed` fails and names the missing type. The mode code is in [`app/src/keiko/`](../app/src/keiko/).
- **Check and preview.** `unmei-play` also hosts `--check` (with `--format text|json`) and `--preview`, in the same exclusive group as the Keiko modes, and neither opens a window. The engine gained a shared `finding` module ([`engine/src/finding.rs`](../engine/src/finding.rs)): one `Finding` with a severity replaced `LoadError` and `Warning`. The engine also lists every asset a pack references and reports the missing ones ([`engine/src/pack/assets.rs`](../engine/src/pack/assets.rs)), and lints the flow ([`engine/src/flow.rs`](../engine/src/flow.rs)). The player decodes those assets in a headless app (`check_app` in [`app/src/composition.rs`](../app/src/composition.rs), [`app/src/check/decode.rs`](../app/src/check/decode.rs)), so the engine stays free of decoders. The mode code is in [`app/src/check/`](../app/src/check/) and [`app/src/keiko/preview.rs`](../app/src/keiko/preview.rs) ([check and preview spec](check-preview-spec.md)).
- **UI plugins.** Every player-facing surface draws from the plugin renderer ([`app/src/presentation/render/`](../app/src/presentation/render/)): the pack's own plugin when it loaded, the embedded reference plugin otherwise ([UI plugin format](ui-plugin-format.md)). The title's two doors are the parts the player still builds itself: the Gallery's backdrop, scrim and back control ([a known limit](ui-plugin-format.md#10-known-limits)), and the Settings door's backdrop, veil and panel, because its `title-settings` surface is not mounted yet ([the format page](ui-plugin-format.md#title-settings)). The reference plugin is RON in [`app/reference-plugin/`](../app/reference-plugin/), embedded at build time. The layout rules are the player's, because they need a laid-out frame ([`app/src/layout/`](../app/src/layout/)). `--export-ui` writes the reference plugin into a pack's `ui/` as an author's starting point ([`app/src/export_ui.rs`](../app/src/export_ui.rs), [`app/src/launch/export.rs`](../app/src/launch/export.rs)). ([UI plugin spec §11](ui-plugin-spec.md#11-the-renderer-and-the-reference-plugin-r16r20-r24-g6))
- **Stage.** Play draws the stage through the engine's stage description ([`engine/src/stage/`](../engine/src/stage/), [stage plugin format](stage-plugin-format.md)): one shared `StageMaterial` shader with tint, brightness and saturation, `stage/` images read from the pack root, background fit and vignette, placed and automatically arranged sprites, speaker focus, looks, sprite tracks, background transitions, `fx` effects, ambient overlays and idle loops. A pack with no loaded stage plugin draws the reference stage. The preview's stage frames come from the same renderer ([stage plugin spec §12](stage-plugin-spec.md#12-the-preview)).
- **One asset root.** `RuntimeConfig` ([`app/src/lib.rs`](../app/src/lib.rs)) holds the pack root, the origin that explains it, the resolver, the dev-mode value and `asset_root`. `asset_root` defaults to `<pack_root>/assets`, and the asset server, `Runtime` and the sound-effect probe read it instead of deriving the folder again. A take points it at the original pack's `assets/` while the sandbox copy supplies the pack's text files, so a take reads assets in place and never copies them ([Keiko spec §4.2](keiko-spec.md#42-the-sandbox-k17)).

## Data flow

This section shows two flows, main steps only. Each node names the module that owns it. The contracts those modules implement are in the [contract map](#contract-map).

### Loading a pack and playing it

The engine decodes and validates a pack directory. A valid pack goes to the script runner, and a pack with errors goes to the startup error screen. The player steps the runner to each Wait. A say or choice Wait goes to presentation and back to the stepper. A decision Wait goes through one resolver request, and the resolved landing returns to the runner.

```mermaid
flowchart TD
    PACK["pack directory<br/>pack.ron · state.ron · scenes/ · npcs/ · assets/"]
    LOAD["engine/src/pack/mod.rs<br/>load_pack decodes every file"]
    VALIDATE["engine/src/pack/validate.rs<br/>whole-pack semantic validation, all diagnostics accumulated"]
    RUNNER["engine/src/runner/mod.rs<br/>ScriptRunner::run parks on a Wait"]
    DRIVE["app/src/core/script.rs<br/>drive_script steps one park"]
    PRESENT["app/src/presentation.rs<br/>presentation assembly"]
    DECIDE["app/src/core/decision.rs<br/>one request through the resolver, one apply path"]
    SCREEN["app/src/failure/error_screen.rs<br/>startup error screen"]

    PACK --> LOAD --> VALIDATE
    VALIDATE -->|"a loaded pack"| RUNNER
    VALIDATE -->|"errors"| SCREEN
    RUNNER --> DRIVE
    DRIVE -->|"Wait::Say, Wait::Choice"| PRESENT
    PRESENT --> DRIVE
    DRIVE -->|"Wait::Decision"| DECIDE
    DECIDE -->|"the resolved landing"| RUNNER
```

### Authoring: from a command to a written file

An authoring command loads the target's pack and checks the file target. One generation session produces a candidate, which the CLI installs in a staged copy of the pack. The engine's loader and validator reload that copy. A valid candidate is written as the one file. An invalid candidate writes nothing, and the feedback returns to the generation session.

```mermaid
flowchart TD
    COMMAND["unmei author npc | author draft"]
    LOADED["cli/src/main.rs<br/>loads the authoring target's pack"]
    TARGET["cli/src/target.rs<br/>checked pack and file targets"]
    GEN["cli/src/gen/ and cli/src/draft.rs<br/>one generation session, attempts and retries"]
    STAGE["cli/src/staging.rs<br/>candidate installed in a staged copy of the pack"]
    ENGINE["engine/src/pack/mod.rs<br/>reload through the real loader and validator"]
    WRITE["cli/src/splice.rs<br/>write_atomic of the one file"]
    NONE["nothing written"]

    COMMAND --> LOADED --> TARGET --> GEN --> STAGE --> ENGINE
    ENGINE -->|"valid"| WRITE
    ENGINE -->|"invalid"| NONE
    NONE -->|"feedback"| GEN
```

## Contract map

Contracts own every behavioral fact. [Guide](../GLOSSARY.md#distribution) pages and sanctioned copies present a contract and link its owner. A sanctioned copy is a text allowed to repeat a contract, and it names the contract section it copies. The sanctioned copies are the controls table in `README.md`, `packaging/player-README.md` and `packaging/author-README.md`. No other text repeats a contract.

This table lists each contract and the pages and copies that present it. The contract-map checkbox in the pull request template (`.github/PULL_REQUEST_TEMPLATE.md`) points a contributor here to update those presentations when a change alters a contract.

In the Presented in column, each name is a file path in a code span, not a link. `README.md` is this repository's public README, and `docs/guide/*` are the Guide's pages. A dash (`—`) means that no page or copy presents the contract, so the file in the first column is the only place it lives.

| Contract | Owns | Presented in |
|---|---|---|
| [`content-format.md`](content-format.md) | pack layout, the `.unmei` dialogue DSL, decision configs and decision points, transitions, manifest and state | `docs/guide/format-overview.md`, `docs/guide/write-your-first-pack.md`, `packaging/author-README.md` |
| [`author-cli.md`](author-cli.md) | `unmei author npc`: command surface, the one write unit, the validation gate, provider configuration, staged validation, authoring-target confinement | `docs/guide/install-the-cli.md`, `docs/guide/author-with-the-cli.md`, `packaging/author-README.md` |
| [`author-cli-drafting.md`](author-cli-drafting.md) | `unmei author draft`: command surface, generation unit, the two-layer gate, provider output, regeneration policy | `docs/guide/write-your-first-pack.md`, `docs/guide/author-with-the-cli.md`, `packaging/author-README.md` |
| [`runtime-hardening.md` § Save slots](runtime-hardening.md#save-slots) | the sibling slot files, the version floor, exact-resume load | `docs/guide/play-the-demo.md`, `packaging/player-README.md` |
| [`runtime-hardening.md` § Menu overlay](runtime-hardening.md#menu-overlay) | the Esc-toggled menu overlay, its contents page and what it offers | `docs/guide/play-the-demo.md`, `packaging/player-README.md` |
| [`runtime-hardening.md` § Audio settings](runtime-hardening.md#audio-settings) | volumes, ranges, defaults and where they persist | — |
| [`runtime-hardening.md` § Player comfort](runtime-hardening.md#player-comfort) | the shipped controls, text speed, auto mode, fullscreen | `README.md`, `packaging/player-README.md` |
| [`runtime-hardening.md` § Text skip](runtime-hardening.md#text-skip) | seen skip, force skip and what cancels each | `README.md`, `packaging/player-README.md` |
| [`runtime-hardening.md` § Runtime failure posture](runtime-hardening.md#runtime-failure-posture) | the postures, the Notice, the startup error screen, the session log | `docs/guide/troubleshooting.md` |
| [`runtime-hardening.md` § Provider seam](runtime-hardening.md#provider-seam) | the narrow resolver the app runs Decisions through | `docs/guide/live-decisions.md` |
| [`runtime-hardening.md` § Read log](runtime-hardening.md#read-log) | read marks, their version equality and their file | `packaging/player-README.md` |
| [`runtime-hardening.md` § Monitor](runtime-hardening.md#monitor) | the developer log drawer, its capture, reader and layout | — |
| [`runtime-hardening.md` § Dev mode](runtime-hardening.md#dev-mode) | the one app-lifetime dev gate and the `--dev` launch grammar | — |
| [`runtime-hardening.md` § Menu and live-session transitions](runtime-hardening.md#menu-and-live-session-transitions--ownership-design), [§ Presentation surfaces](runtime-hardening.md#presentation-surfaces--decided-partition), [§ Shipping composition](runtime-hardening.md#shipping-composition--proof-gated-shared-owner) | who owns a transition, a presentation surface and the shipped plugin selection | — |
| [`title-and-menu.md` § Decisions settings](title-and-menu.md#decisions-settings) | the key row, key validation, and where the key is stored and applied | `docs/guide/live-decisions.md`, `packaging/player-README.md` |
| [`title-and-menu.md`](title-and-menu.md) | the title's states, layout and type system, the Gallery, the Timeline and the Backlog | `README.md`, `docs/guide/play-the-demo.md`, `packaging/player-README.md` |
| [`decisions-scale.md`](decisions-scale.md) | why batching and prefetch wait, the flip trigger, the rejected cache | — |
| [`release-certification.md`](release-certification.md) | candidate identity, the release set and its blocking evidence, artifact custody, staged publication | — |
| [`release-certification.md` § Platform support](release-certification.md#platform-support) | Windows x64, Linux x64 (authoring CLI and headless modes vs. desktop play), macOS, what is not offered and Linux desktop bug triage | `README.md`, `packaging/player-README.md`, `packaging/author-README.md`, `docs/guide/play-the-demo.md`, `docs/guide/troubleshooting.md`, `docs/guide/install-the-cli.md`, `docs/guide/test-your-pack.md`, `CONTRIBUTING.md`, `docs/testing.md` |
| [`slice-save-audio.md`](slice-save-audio.md) | the slice's persisted payload, exact-resume semantics, the audio posture | — |
| [`testing.md`](testing.md) | the test-selection policy: what each crate tests, replacing an external dependency, the validation gates and the shipped-path evidence | — |
| [`test-time-spec.md`](test-time-spec.md) | test time: the targets, the measurement protocol, the nextest runner and its `quick` profile, the dependency profile, the harness changes and agent test selection | — |
| [`testing-behavioral-protection.md`](testing-behavioral-protection.md) | the required behavioral protections and the evidence for each | — |
| [`testing-coverage-evidence.md`](testing-coverage-evidence.md) | what a coverage claim must measure, report and retain | — |
| [`testing-human-smoke.md`](testing-human-smoke.md) | the retired human smoke checklist, where its cases went and the residuals it leaves | — |
| [`agents/comments.md` § Budget gate](agents/comments.md#budget-gate) | the comment budget: `scripts/no-new-comments.py`, the sharded `.comment-baseline/` digests, the exempt forms and the `--tighten`, `--admit` and `--reword` routes | — |
| [`keiko-spec.md`](keiko-spec.md) | the Keiko modes, the case format and steps, takes, observations, decisions, fixtures and faults, stepping, exploration, output and the release run | `docs/guide/test-your-pack.md` |
| [`check-preview-spec.md`](check-preview-spec.md) | `--check` and `--preview`: the finding and its rule ids, all-at-once loading, the asset and flow rules, the case rules, the output and exit codes, and the preview's frames | `docs/guide/write-your-first-pack.md`, `docs/guide/test-your-pack.md` |
| [`ui-plugin-spec.md`](ui-plugin-spec.md) | UI plugins: the `ui/` folder, tokens, node kinds, surfaces and copy keys, motion, caps, the `ui.*` rules, the plugin outcome, the boot fallback, `--export-ui` and variant E as the reference plugin | — |
| [`authoring-profile-spec.md`](authoring-profile-spec.md) | the authoring profile: the `author/` folder, the style guide and voices, the lint rules, the draft gate's lint step and the `author.*` rules | `examples/demo-pack/AGENT-GUIDE.md` |
| [`ui-sounds-speaker-style-spec.md`](ui-sounds-speaker-style-spec.md) | UI sounds and speaker style: interface events, the `sounds` and `speakers` maps, pace, voice blips, the Voice blips setting and the suggested text speed | — |
| [`stage-plugin-spec.md`](stage-plugin-spec.md) | the stage plugin: the `stage/` folder, named positions, backgrounds, looks and focus, the stage shader, tracks, transitions, `fx`, ambient and idle loops, Reduce motion and the `stage.*` rules | `docs/stage-plugin-format.md` |
| [`language-pack-spec.md`](language-pack-spec.md) | language packs: `lang/<tag>/`, built-in copy, Backlog with source keys, live switching, embedded Noto fallbacks, `--preview --lang`, `author/profile.ron` translations and `unmei author translate` | `docs/language-pack-format.md` |
| [ADR 0001 — RON for the pack's structured content](adr/0001-ron-for-structured-content.md) | RON is the pack format; LLM-facing JSON is converted at the CLI boundary | — |
| [ADR 0002 — Line-oriented dialogue DSL without conditionals](adr/0002-line-oriented-dsl-without-conditionals.md) | no indent stack; conditionals excluded there and added by ADR 0004 | — |
| [ADR 0003 — Decision points: judgment in data, flow in script](adr/0003-decision-points-judgment-in-data-flow-in-script.md) | the config in the NPC file, one `decide` line in the scene | — |
| [ADR 0004 — Conditionals in the dialogue DSL](adr/0004-conditionals-in-the-dialogue-dsl.md) | flat `if`/`else`/`endif`, and a state key's declared kind is fixed | — |
| [ADR 0005 — noul and score question types land on labels](adr/0005-noul-and-score-question-types.md) | two question types, each still landing the script on a label | — |
| [ADR 0006 — Four sibling save slots with an additive version floor](adr/0006-save-slots-on-disk-format-and-version-policy.md) | slot files written atomically, a version floor that refuses zero and newer | `docs/guide/play-the-demo.md`, `packaging/player-README.md` |
| [ADR 0007 — A sectioned, unversioned settings file beside the pack](adr/0007-settings-file-beside-the-pack.md) | one preferences file, defaults applied field by field | `packaging/player-README.md` |
| [ADR 0008 — Player-first failure posture](adr/0008-player-first-failure-posture.md) | failures classified by what the player can do next; one Notice | — |
| [ADR 0009 — One narrow decision-resolver seam without a vendor abstraction](adr/0009-decision-resolver-seam.md) | no vendor abstraction; one narrow resolver trait | — |
| [ADR 0010 — Credentials live in a user-level file](adr/0010-credentials-live-in-a-user-level-file.md) | the key in one user-level plain-text file, never in the pack | `docs/guide/live-decisions.md`, `packaging/player-README.md` |
| [ADR 0011 — The read log as a third persistence class](adr/0011-read-log-as-a-third-persistence-class.md) | read marks keyed by scene and authored line, strict version equality | `packaging/player-README.md` |
| [ADR 0012 — Menu decisions and live-session recipes have separate owners](adr/0012-menu-and-live-session-transition-ownership.md) | navigation stays in the menu; entry and replacement recipes in a session module | — |
| [ADR 0013 — One realization owner per presentation surface](adr/0013-presentation-surface-partition.md) | a thin assembly coordinator over one owner per surface | — |
| [ADR 0014 — CLI diagnostics are categorical; terminal content masks known credentials](adr/0014-cli-diagnostics-and-terminal-credential-safety.md) | fixed diagnostic categories; configured keys masked in output | — |
| [ADR 0015 — NanoGPT is the one provider](adr/0015-nanogpt-is-the-one-provider.md) | NanoGPT replaces OpenRouter for the runtime and the CLI; an OpenRouter-format key is never sent | `docs/guide/live-decisions.md`, `packaging/player-README.md`, `packaging/author-README.md` |
| [ADR 0016 — The comment baseline holds a digest per comment](adr/0016-comment-baseline-holds-digests.md) | the gate's baseline records each frozen comment's digest, not a per-file count | — |
| [GLOSSARY § Content & packs](../GLOSSARY.md#content--packs) | content pack, manifest, default pack, entry scene, declared scene order, plugin kind | `docs/guide/format-overview.md`, `packaging/author-README.md` |
| [`GLOSSARY.md` § Scripts](../GLOSSARY.md#scripts) | scene, say-line, run, label, player choice, conditional, state map | `docs/guide/write-your-first-pack.md`, `packaging/author-README.md` |
| [`GLOSSARY.md` § Saving](../GLOSSARY.md#saving) | sidecar, save slot, autosave, legacy save, unreadable slot | `docs/guide/play-the-demo.md`, `packaging/player-README.md` |
| [`GLOSSARY.md` § Reading](../GLOSSARY.md#reading) | read log, visited scene, arrival status, seen skip, force skip | `packaging/player-README.md` |
| [`GLOSSARY.md` § Pause & menu](../GLOSSARY.md#pause--menu) | menu overlay, presentation pause, input ownership, title, Gallery, Timeline | `packaging/player-README.md` |
| [`GLOSSARY.md` § UI plugins](../GLOSSARY.md#ui-plugins) | UI plugin, reference plugin, plugin renderer, copy key, interface event, speaker style, voice blip | `examples/demo-pack/AGENT-GUIDE.md` |
| [`GLOSSARY.md` § Stage plugins](../GLOSSARY.md#stage-plugins) | stage plugin, reference stage, look, ambient loop | `docs/stage-plugin-format.md`, `examples/demo-pack/AGENT-GUIDE.md` |
| [`GLOSSARY.md` § Failures](../GLOSSARY.md#failures) | Notice, silent degradation, defensive failure and the error screen, beside the dev-mode and Monitor terms | `docs/guide/troubleshooting.md` |
| [`GLOSSARY.md` § Settings](../GLOSSARY.md#settings) | settings file, credential file, text speed, auto mode, Decisions group, key row | `packaging/player-README.md` |
| [`GLOSSARY.md` § Authoring](../GLOSSARY.md#authoring) | draft, preparation failure, terminal mask, authoring profile, voice, lint rule | `packaging/author-README.md`, `examples/demo-pack/AGENT-GUIDE.md` |
| [`GLOSSARY.md` § Decisions](../GLOSSARY.md#decisions) | NPC, question type, legend, action, decision point, landing key, criterion, fallback, resolver, model pin | `docs/guide/live-decisions.md`, `packaging/author-README.md` |
| [`GLOSSARY.md` § Distribution](../GLOSSARY.md#distribution) | release version, player archive, CLI archive, Guide, format version | `README.md`, `docs/guide/play-the-demo.md`, `packaging/player-README.md` |
| [`GLOSSARY.md` § Testing](../GLOSSARY.md#testing) | Keiko, case, step, take, observation, stepping, exploration, finding | `docs/guide/test-your-pack.md` |

*(Amended 2026-12-12, with the UI plugin build's close-out: the [UI plugin spec](ui-plugin-spec.md) row no longer reads "not built", and the glossary's UI plugins section gains its row. The format and its static rules, the renderer, variant E as the reference plugin and the `--check`, `--preview` and `--export-ui` flags are built and merged to `main`, and [UI plugin spec §14](ui-plugin-spec.md#14-amendments) lists each contract the build amended.)*

*(Amended 2026-12-13: the [authoring profile spec](authoring-profile-spec.md) row no longer reads "not built", and the glossary's Authoring section gains authoring profile, voice and lint rule. The `author/` folder, the style guide and the voices, the five lint kinds and the `author.*` findings are built, and the demo pack ships a profile of its own. [Authoring profile spec §10](authoring-profile-spec.md#10-amendments) lists each contract the build amended.)*

*(Amended 2026-12-16: the [test-time spec](test-time-spec.md) row no longer reads "not built". The nextest configuration and its `quick` profile, the dependency profile, the agent test-selection rule, the CI nextest step and the trail fix are built on `spec/310-test-time`; the spec's status line lists the issues that built it.)*

*(Amended 2026-12-17: the [UI sounds and speaker style spec](ui-sounds-speaker-style-spec.md) row no longer reads "not built", and the glossary's UI plugins row gains interface event, speaker style and voice blip. The interface events, the `sounds` and `speakers` maps, pace, voice blips, the Voice blips setting and the suggested text speed are built, and [UI sounds and speaker style spec §13](ui-sounds-speaker-style-spec.md#13-amendments) lists each contract the build amended.)*

*(Amended 2026-12-19: the [stage plugin spec](stage-plugin-spec.md) row no longer reads "not built", the package layout also names `stage/`, and a new glossary section holds the stage terms. The format, its static rules, the stage shader, tracks, transitions, effects, loops, Reduce motion and the preview's stage frames are built, and [stage plugin spec §15](stage-plugin-spec.md#15-amendments) lists each contract the build amended.)*

*(Amended 2026-12-19, with the language-pack build: the [language-pack spec](language-pack-spec.md) row is presented in `docs/language-pack-format.md`, the package layout also names `lang/`, and the glossary adds language pack and stale translation. The format, its static rules, built-in copy, live switching, embedded Noto fallbacks, cross-language layout checks, `--preview --lang`, authoring profile translations and the translation CLI are built, and [language pack spec §13](language-pack-spec.md#13-amendments) lists each contract the build amended.)*
