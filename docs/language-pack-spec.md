---
title: "Language packs: build-ready spec"
summary: The build-ready spec for language packs, covering lang/<tag>/, built-in copy, Backlog, live switching, Noto fallbacks, check, preview and drafting.
keywords:
  - content-pack
  - presentation-surface
  - pack-validation
  - authoring-cli
  - settings-file
  - failure-posture
  - diagnostics
---
# Language packs: build-ready spec

**Status (2026-12-19).** **Built** on the integration branch `spec/358-language-packs`: the `lang/` format and its static rules, built-in copy, Backlog source keys, Settings Language control, live switching, embedded Noto fallback faces, cross-language layout checks, `--preview --lang`, authoring-profile translations and `unmei author translate` ship across the branch's slices. *(Amended 2026-12-19, with the language-pack build.)* This page turns the accepted [plugin family requirements](plugin-family.md#2-language-packs) L1–L11 and the deferred translation guidance from [A2](plugin-family.md#6-authoring-profile) into a build-ready spec. The decisions marked *decided 2026-12-19* come from the maintainer's requirements review on [issue #13](https://github.com/SairaDev02/unmei-vn/issues/13).

**What this spec covers.** A new plugin kind, the **language pack**: one `lang/<tag>/` folder per translation beside `pack.ron`, read by the player and the author CLI. With no `lang/` folder, a pack behaves exactly as today, and no Language control appears in Settings.

**Four build slices** (*decided 2026-12-19*). Each slice is complete and mergeable on its own.

1. **Backlog with source keys** (§5): [Backlog](title-and-menu.md#backlog) built storing source keys and captured `{var}` values, with `play.log` and `contents.section.backlog` in the UI interface and reference plugin.
2. **Engine language packs, built-in copy and `--check`** (§1–§4, §8–§10): `pack.ron`'s `language`, `engine/src/lang/`, built-in copy tables (`en-US`, `ja`, `zh-Hans`, `es`), `ScriptRunner` source lookup and `lang.*` static rules in `--check`.
3. **Player switching, Settings, Noto fallbacks, `--preview` and Keiko** (§5–§7, §10, §12): `play.language`, `settings.language`, live re-rendering across play, menus and Backlog, Parley/Fontique embedded Noto faces and `FONT_LICENSES`, cross-language layout checks, `--preview --lang`, Keiko `setting language`, showcase and fixtures.
4. **Authoring translation guidance and `unmei author translate`** (§11): `translations` in `author/profile.ron` and the `unmei author translate` CLI subcommand.

Done when §14's rules pass.

---

## 1. Source language, tags and the folder (F1, F2, F3, L3, L6)

*Decided 2026-12-19.*

- **Source language in `pack.ron` (L3).** `pack.ron` gains an optional `language` string field, defaulting to `"en-US"`. An invalid tag in `pack.ron` is `pack.manifest`.
- **Restricted BCP 47 tag grammar.** Every language tag (in `pack.ron`, `lang/<tag>/`, `author/profile.ron` and CLI flags) matches one of four canonical ASCII forms:
  - `ll` (2 lowercase ASCII letters, e.g. `ja`, `es`);
  - `ll-RR` (2 lowercase letters, hyphen, 2 uppercase ASCII letters, e.g. `en-US`, `pt-BR`);
  - `ll-Ssss` (2 lowercase letters, hyphen, 1 uppercase + 3 lowercase ASCII letters, e.g. `zh-Hans`, `zh-Hant`);
  - `ll-Ssss-RR` (all three subtags in canonical casing, e.g. `zh-Hans-CN`).
- **One folder per translation.** Translations live in `lang/<tag>/`. A subfolder whose name does not match the tag grammar is `lang.tag.invalid`. A subfolder whose tag equals `pack.ron`'s source `language` is `lang.tag.duplicate-source`. Non-directory entries directly under `lang/` are `lang.file.read`.
- **File layout inside `lang/<tag>/`.**
  - `lang/<tag>/lang.ron` (required): `format_version: 1` matched exactly (`lang.version` otherwise), required non-blank display `name` (the language's own name, e.g. `"日本語"`), and optional `pack_name`, `tagline`, `speakers`, `values` and `copy`. A `lang/<tag>/` folder without `lang.ron` is `lang.file.read`.
  - `lang/<tag>/scenes/<scene_id>.ron` (optional, one per scene): optional `say` and `choices` maps. Any file outside `lang.ron` and `scenes/*.ron` is `lang.parse`.
- **Per-language failure isolation (F3, L6).** Each `lang/<tag>/` loads and validates independently. Any `lang.*` error drops that language as a whole (it is not offered in Settings, and the reason is logged) without affecting other valid languages, the source language, or the UI and stage plugins.

```ron
// lang/ja/lang.ron
(
    format_version: 1,
    name: "日本語",
    pack_name: "運命デモ",
    tagline: "短い物語",
    speakers: {
        "ace": "エース",
        "Teacher": "先生",
    },
    values: {
        "mood": {
            "cold": "冷たい",
            "warm": "温かい",
        },
    },
    copy: {
        "play.deciding": "{npc}は返事を考えている…",
    },
)
```

```ron
// lang/ja/scenes/reunion.ron
(
    say: {
        ("Ace", "You came back, {mood}."): "戻ってきたのか、{mood}な。",
        ("Narrator", "The rain stops."): "雨が止んだ。",
    },
    choices: {
        "Stay silent": "黙っている",
        "Answer honestly": "正直に答える",
    },
)
```

Unknown fields, non-UTF-8 bytes, invalid RON or a blank `name` are `lang.parse`.

## 2. Content keys, speakers, values and placeholders (L1, L5, L7, L11)

*Decided 2026-12-19.*

- **Say-lines (`say`).** Keyed by `(speaker, source_text)` inside `scenes/<scene_id>.ron`, where `speaker` and `source_text` match the uninterpolated `Line::Say` as authored in `scenes/<scene_id>.unmei`. Identical `(speaker, source_text)` pairs within one scene share one translation.
- **Choices (`choices`).** Keyed by `source_text` inside `scenes/<scene_id>.ron`, matching the authored option text in `Line::Choice`. Identical option texts within one scene share one translation.
- **Metadata (`pack_name`, `tagline`).** `pack_name` must be non-blank when set (`lang.parse`). `tagline` follows `pack.ron`'s printable-character rule (`lang.parse`) and length warning (`pack.manifest.tagline-length` equivalent is omitted; layout checks verify fit).
- **Speakers (`speakers`).** Keyed by the engine's speaker match (`engine/src/content/speaker.rs`), matching `author/profile.ron` and `ui/tokens.ron`: NPC id or display `name` ignoring case, or raw source speaker text for non-NPC speakers. Two keys resolving to one speaker are `lang.parse`. A `"Narrator"` key (ignoring case) is `lang.parse`, because narration has no name tab. Translated speaker/NPC names render on:
  - dialogue name tabs;
  - Backlog say entries;
  - `play.deciding` (`{npc}`);
  - Backlog decision entries (`backlog.decided`: `"{npc} decided"`).
- **State string values (`values`, L7).** Scoped by state key (`BTreeMap<String, BTreeMap<String, String>>`), validated against declared `String` keys in `state.ron`. During interpolation of a `{var}` placeholder whose runtime value is a `StateValue::String(s)`, presentation looks up `values[var][s]` and falls back to `s` when absent. Numbers and bools always render as set by the script. An entry whose state key does not exist in `state.ron` or is not declared `String` is `lang.stale` (warning, ignored at runtime).
- **Placeholders (L7).** Every translated say-line must carry the exact set of `{var}` placeholders of its source line (order may differ) and well-formed `{var}` syntax. A dropped, added or malformed placeholder is `lang.placeholder` (error, failing that language). Choice text does not interpolate `{var}`.
- **Scene ids and Decisions (L1, L11).** Scene ids in Timeline, Continue, Contents headings and Backlog stay untranslated in v1. NPC decision instructions and criteria are never translated (L11).

## 3. Built-in interface copy and precedence (L2)

*Decided 2026-12-19.*

- **Starter built-in set.** `engine/src/copy/` ships complete translations of every copy key in `engine/src/copy/table.rs` (including the new Backlog and Language setting keys) for four languages: `en-US` (baseline), `ja`, `zh-Hans` and `es`. A unit test asserts every built-in table covers 100% of `copy::KEYS` with matching placeholder sets.
- **BCP 47 prefix matching.** Looking up a built-in table for `<tag>` tries: exact tag, then dropping the region subtag (`zh-Hans-CN` to `zh-Hans`, `ja-JP` to `ja`), then dropping the script subtag if a base-language table exists, then `en-US`.
- **Copy lookup precedence.**
  - When the active language is the pack's **source language**: `ui/plugin.ron` `copy[id]` → built-in table for source tag → `en-US`.
  - When the active language is a **translation `<tag>`**: `lang/<tag>/lang.ron` `copy[id]` → built-in table for `<tag>` → `en-US`. A UI plugin's source-language `copy` override is never shown under a translation (L2).
- **Copy override validation.** Every `lang.ron` `copy` entry must name a key in `copy::KEYS` (`lang.copy.unknown`), stay within 512 Unicode scalar values (`lang.cap`), and preserve the key's exact placeholder set (`lang.placeholder`).

## 4. Completeness, partial display and stale entries (L5, L6)

*Decided 2026-12-19.*

- **Translatable entry set.** A pack's translatable source entries are:
  1. `pack_name` (1);
  2. `tagline` (1 when set in `pack.ron`, 0 when absent);
  3. every unique `(scene_id, speaker, source_text)` say-line across all loaded scenes;
  4. every unique `(scene_id, source_text)` choice option across all loaded scenes;
  5. every distinct non-`Narrator` speaker matched across all loaded scenes (deduplicated by `engine/src/content/speaker.rs`).
- **Completeness.** `valid_translated` counts how many entries in that set have a non-empty matching translation in `lang/<tag>/`. A language is **complete** when `valid_translated == total` (or `total == 0`) and **partial** otherwise. `values` and `copy` overrides do not affect completeness.
- **Display in Settings.** A complete language displays `<Name>`. A partial language displays copy key `settings.language.partial` (`"{name} · Partial ({percent}%)"`), where `percent = (valid_translated * 100) / total`, clamped to at most `99` whenever `valid_translated < total` so an incomplete translation never shows `100%`.
- **Fallback and stale entries.** Missing or stale entries display their source-language text at runtime. An entry in `lang/<tag>/` is **stale** when its scene file names no loaded scene, its `(speaker, source_text)` or `source_text` matches no line in that scene, its `speakers` key matches no speaker used in any scene, its `tagline` is set when `pack.ron` has no tagline, or its `values` key is missing or non-string in `state.ron`. Stale entries are never shown and each produces a `lang.stale` warning.

## 5. Live lookup, saves and Backlog (L8, G5)

*Decided 2026-12-19.*

- **Uninterpolated lookup without changing saves.** `ScriptRunner` exposes methods returning the active uninterpolated source say-line `(scene_id, speaker, source_template)` and active source choice options by reading `self.pack.scenes[&self.scene_id].lines[self.pc - 1]` (an invariant `engine/src/save/position.rs` already enforces) alongside `self.state()`. `Wait`, `SaveFile` and `SAVE_VERSION` do not change ([ADR 0006](adr/0006-save-slots-on-disk-format-and-version-policy.md)). Every existing save renders in the active language immediately on load.
- **Backlog (Slice 1).** Implements [title-and-menu.md § Backlog](title-and-menu.md#backlog) in `app/` storing source keys from day one:
  - Say entry: `scene_id`, raw `speaker` (`None` for `Narrator`), uninterpolated `source_template`, and `captured_vars: BTreeMap<String, StateValue>` holding only the `{var}` values referenced by that line at park time.
  - Choice entry: `scene_id` and authored `source_text`.
  - Decision entry: `npc_id`, rendered through copy key `backlog.decided` (`"{npc} decided"`) using the translated NPC name.
- **UI surface additions (Slice 1).** Unreserves `play.log` and `play.quick.log` on the `play` surface, adds `contents.section.backlog` and the Backlog slots/copy keys on `contents`, and updates `app/reference-plugin/` and existing repo fixture UI plugins to place them.
- **Live switching.** Changing the language in Title Settings or Esc Menu Settings re-renders every mounted surface (dialogue box, choices, Backlog, menus, title wordmark and tagline) on the next sync without resetting runner position, reveal progress, auto dwell or the read log ([ADR 0011](adr/0011-read-log-as-a-third-persistence-class.md)).

## 6. Settings file and Settings UI (L4)

*Decided 2026-12-19.*

- **Settings file ([ADR 0007](adr/0007-settings-file-beside-the-pack.md)).** `PlaySettings` gains an additive `language: Option<String>` field (`#[serde(default)]`, omitted when `None`). `None` selects the pack's source language. A stored tag that matches neither the source language nor any valid `lang/<tag>/` falls back to the source language, logs one warning and stays untouched on disk until the player saves Settings.
- **Language control (`settings.language`).** Sits in the Play group of Settings (both Title Settings and Esc Menu Settings), cycling through the pack's source language followed by every valid `lang/<tag>/` in ascending tag order, matching the Text speed control's interaction. Copy key `settings.control.language` defaults to `"Language"`.
- **Visibility and UI plugin compatibility.** The Language row is hidden (and excluded from the focus walk) when the pack has zero valid `lang/<tag>/` folders. In `engine/src/ui/interface.rs`, `settings.language` is required on `settings` and `title-settings` **only when the pack has a `lang/` folder**, and optional otherwise (mirroring `settings.voice-blips`), so existing single-language UI plugins keep `format_version: 1` without error.

## 7. Embedded Noto fallback faces (L9)

*Decided 2026-12-19.*

- **Bundled fallback faces.** `app/` embeds Regular-weight faces via `include_bytes!`:
  - `Noto Sans` (extended Latin, Greek, Cyrillic, Vietnamese);
  - `Noto Sans CJK` (Japanese, Simplified Chinese, Traditional Chinese, Korean);
  - `Noto Sans Thai`;
  - `Noto Sans Devanagari`;
  - `Noto Sans Arabic`.
- **Parley/Fontique registration.** At startup (in both windowed play and headless `--preview` / Keiko), `app/` registers the embedded fallback bytes into Bevy 0.19's `FontCx.collection` (`fontique::Collection`) and configures per-script fallbacks. The five bundled faces (`IBM Plex Sans`, `Fira Mono`) and any UI plugin shipped faces stay primary; Noto resolves only missing codepoints, deterministically even in containers without OS fonts.
- **Licensing and packaging.** The Noto OFL-1.1 license files live beside the embedded fonts under `app/assets/fonts/` and are copied into the player archive by `FONT_LICENSES` in `scripts/package_lib.py` (listed in [release-certification.md](release-certification.md)). Because the fonts are embedded binary assets rather than Cargo crates, `packaging/about.toml` and `deny.toml` do not change.
- **Layout direction.** LTR layout only; RTL UI mirroring is out of scope (§15).

## 8. Confinement and caps (F1)

Every `lang/` and `lang/<tag>/` folder is read through `engine/src/plugin_folder/` (relative paths only, no `..`, no absolute paths, no symlink escape; violations are `lang.path.escape` before any read). No network access is ever performed.

Each cap is inclusive; exceeding one is `lang.cap` (error, failing that language, or the pack's `lang/` walk past the language cap):

| Cap | Limit |
|---|---|
| Language folders in `lang/` | 64 |
| Files in one `lang/<tag>/` | 256 |
| One file | 1 MiB |
| All files in one `lang/<tag>/` | 16 MiB |
| One `copy` override | 512 Unicode scalar values |
| Entries in `speakers` | 256 |
| State keys in `values` | 256 |
| Value entries per state key in `values` | 256 |

## 9. Rule ids (C3)

Each joins [check-preview-spec.md §4](check-preview-spec.md#4-rule-ids-c3) and `unmei_engine::finding::rules`.

| Id | Severity | Covers |
|---|---|---|
| `lang.file.read` | error | Unreadable `lang/` or `lang/<tag>/` file, non-directory directly in `lang/`, or `lang/<tag>/` missing `lang.ron`. |
| `lang.parse` | error | Invalid RON, non-UTF-8 bytes, unknown field, blank `name` or `pack_name`, stray file outside `lang.ron` and `scenes/*.ron`, duplicate resolved speaker key or `Narrator` in `speakers`. |
| `lang.version` | error | A `format_version` other than `1`. |
| `lang.path.escape` | error | A path or symlink leaving `lang/` or `lang/<tag>/`. |
| `lang.cap` | error | Any §8 cap exceeded. |
| `lang.tag.invalid` | error | A `lang/<tag>/` folder name outside §1's BCP 47 grammar. |
| `lang.tag.duplicate-source` | error | A `lang/<tag>/` folder whose tag equals `pack.ron`'s source `language`. |
| `lang.copy.unknown` | error | A `copy` override key not in `copy::KEYS`. |
| `lang.placeholder` | error | A translated say-line or `copy` override with missing, extra or malformed `{var}` placeholders. |
| `lang.partial` | warning | One summary warning per valid partial language, reporting translated/total counts and percentage. |
| `lang.stale` | warning | One warning per stale scene file, say-line, choice, speaker, tagline or state-value key. |

`pack.manifest` also covers an invalid `language` tag in `pack.ron`.

## 10. `--check`, `--preview` and Keiko (C1–C5)

- **`--check`.** Loads and validates every `lang/<tag>/` after the pack. Emits all §9 findings (errors fail `--check` with exit 1; `lang.partial`, `lang.stale` and per-language `author.lint.*` are warnings). Runs `app/src/layout/` checks over the source language and every valid `lang/<tag>/`, catching CJK or expanded-text overflow and contrast issues.
- **`--preview`.** Gains optional `--lang <TAG>` (`unmei-play [PACK_DIR] --preview DIR [--lang TAG] ...`). Defaults to the pack's source language. Fails with exit 1 if `<TAG>` is invalid, absent or failed validation.
- **Keiko.** `SETTING_SCHEMA` adds a string setting kind for `setting language <tag>` in `.keiko` headers. Control ids gain `settings.language`, `play.log` and `contents.section.backlog`.

## 11. Translation guidance and `unmei author translate` (A2, A4, L10, L11)

*Decided 2026-12-19.*

- **Translation guidance in `author/profile.ron` (A2).** `author/profile.ron` keeps `format_version: 1` and gains an optional `translations: BTreeMap<String, TranslationProfile>` field, keyed by §1's BCP 47 tag. Each entry holds:
  - optional `file` (confined to `author/`) or inline `text` (at most one; both is `author.parse`);
  - optional `glossary: BTreeMap<String, String>` (source term to target term);
  - optional `rules: Vec<Rule>` using [authoring-profile-spec.md §3](authoring-profile-spec.md#3-lint-rules-a5)'s rule kinds except `speakers` (a `speakers` rule inside `translations` is `author.rule.invalid`).
  Top-level `rules` stay source-language-only. `translations.<tag>.rules` gate `unmei author translate` (including `in_check: false` rules) and emit `author.lint.*` warnings over `lang/<tag>/scenes/*.ron` in `--check`. Caps: at most 64 `translations` entries, 512 `glossary` entries and 128 `rules` per language (`author.cap`).
- **Command surface (L10).**
  ```text
  unmei author translate <SCENE_ID> --lang <TAG> [--all] [-i|--interactive] [--brief TEXT | --brief-file FILE] [--pack DIR] [--model MODEL] [--base-url URL] [--dry-run]
  unmei author translate --meta --lang <TAG> [--all] [-i|--interactive] [--brief TEXT | --brief-file FILE] [--pack DIR] [--model MODEL] [--base-url URL] [--dry-run]
  unmei author translate --status [--lang TAG] [--pack DIR]
  ```
  - `--status` reports per-language completeness, missing entries and stale entries with no provider call.
  - Default mode drafts missing and stale entries only (`--all` re-drafts every entry in the target).
  - Invalid `author/profile.ron` stops before any provider call (A3). `unmei author npc` ignores `lang/` and `translations` (A6, L11).
- **Prompt, gate and atomic write.** Prompt context includes the pack's `pack.glossary.md`, `author/` style guide and voices, `translations.<tag>` guidance/glossary/rules, target scene source lines and surrounding context. The validation gate checks RON structure, exact `{var}` placeholder preservation (`lang.placeholder`), copy-key placeholders/caps (for `--meta`), and `translations.<tag>.rules`, retrying up to 3 attempts with structured corrections before failing with nothing written. On success (unless `--dry-run`), writes the target file atomically after verifying unchanged content on disk (creating a minimal `lang/<tag>/lang.ron` with `format_version: 1` when translating a new language).
- **Interactive review (`-i`).** Walks each drafted entry in order, prompting `accept`, `discard`, free-text feedback (re-drafts that entry through the same gate) or `accept-rest` (accepts all remaining valid entries in the batch).

## 12. Fixtures, showcase and docs

*Decided 2026-12-19.*

- **Fixture packs** beside the check fixtures: one per §9 error rule id, plus partial, stale, per-language lint and cross-language layout-overflow fixtures.
- **Showcase pack.** A dedicated multi-language showcase pack (complete + partial translations, including a CJK language) exercising live switching, Backlog re-rendering, Noto fallback rendering and `--preview --lang`.
- **Demo pack and reference plugin:**
  - `examples/demo-pack/` stays single-language; only `AGENT-GUIDE.md` gains a language-pack section.
  - `app/reference-plugin/` gains Backlog (`play.log`, `contents.section.backlog`, Backlog body) in Slice 1 and `settings.language` in Slice 3, and nothing else.
- **Docs on build merge.** Add `docs/language-pack-format.md` and add **language pack** and **stale translation** to `GLOSSARY.md`.

## 13. Amendments

**On this page's merge**, each with a dated pointer here:
- [plugin-family.md §2, §8 and §9](plugin-family.md#9-left-to-the-spec): settles L1–L11's open points (partial display, `--preview --lang`, `--status`, Backlog Slice 1, and `FONT_LICENSES` vs `packaging/about.toml`).
- [architecture.md § Contract map](architecture.md#contract-map): adds this page's row, marked not built.

**On each build slice's merge**:
- Slice 1: [title-and-menu.md § Backlog](title-and-menu.md#backlog) (marks built, source-key storage and `backlog.decided`), [ui-plugin-format.md](ui-plugin-format.md) (`play.log`, `contents.section.backlog`), [keiko-spec.md](keiko-spec.md).
- Slice 2: [content-format.md](content-format.md#2-pack-layout) (`lang/` and `pack.ron` `language`), [check-preview-spec.md §4](check-preview-spec.md#4-rule-ids-c3) (§9 ids), [architecture.md](architecture.md#crate-boundaries-and-invariants) (`engine/src/lang/`).
- Slice 3: [ADR 0007](adr/0007-settings-file-beside-the-pack.md) (`play.language`), [title-and-menu.md § Type system](title-and-menu.md#type-system) (Noto fallback faces), [release-certification.md](release-certification.md) (`FONT_LICENSES`), [ui-plugin-format.md](ui-plugin-format.md#settings) (`settings.language`), [check-preview-spec.md §1](check-preview-spec.md#1-commands-c1) (`--preview --lang`), [keiko-spec.md](keiko-spec.md) (`setting language`).
- Slice 4: [authoring-profile-spec.md](authoring-profile-spec.md) (`translations` field), [author-cli-drafting.md](author-cli-drafting.md) (pointer to translation drafting), [architecture.md § Contract map](architecture.md#contract-map) (drops "not built").

## 14. Validation rules (the build's test list)

1. **Slice 1 (Backlog):** Every rule in [title-and-menu.md § Backlog §8](title-and-menu.md#8-validation-rules-the-builds-test-list) passes; say entries snapshot source keys plus captured `{var}` values, choice entries store source keys, and decision entries render via `backlog.decided`; `SaveFile` and `SAVE_VERSION` stay unchanged.
2. **Slice 2 (Engine & static check):** A pack without `lang/` behaves identically with zero `lang.*` findings.
3. Invalid `pack.ron` `language` is `pack.manifest`; every §9 error id has a fixture reported by `--check --format json` with exit 1; each §8 cap is tested at its limit and one over; `..`, absolute paths and symlink escapes are `lang.path.escape` before any read.
4. A broken `lang/<tag>/` is dropped alone while valid sibling languages, the source language and the UI plugin load normally.
5. Built-in copy tables for `en-US`, `ja`, `zh-Hans` and `es` cover every `copy::KEYS` entry with exact placeholder sets; BCP 47 prefix matching resolves `ja-JP` to `ja` and unshipped tags to `en-US`; translation copy precedence never falls back to `ui/plugin.ron`'s source-language copy.
6. `lang.partial` emits one summary warning per partial language with floor-rounded percentage capped at `99`; `lang.stale` emits one warning per stale entry and never fails `--check`.
7. `ScriptRunner` returns uninterpolated source say-lines and choices after normal play and after loading v1–v3 saves without changing `SaveFile`.
8. **Slice 3 (Player, Settings, Noto, preview, Keiko):** Settings hides `settings.language` on single-language packs and cycles source plus valid `lang/<tag>/` folders when present; `play.language` persists in `<pack-dir>.settings.ron` and falls back cleanly on unknown tags.
9. Custom UI plugins without `settings.language` pass on single-language packs and fail `ui.slot.missing` on packs with `lang/`.
10. Switching language in Title Settings or Esc Menu Settings updates dialogue, choices, speaker names, `play.deciding`, `values` interpolation, menus and full Backlog history live without altering position, reveal or read log.
11. Embedded Noto fallback faces render CJK, Arabic, Devanagari and Thai glyphs in headless `--preview --lang` without OS fonts, while bundled/shipped faces remain primary; `FONT_LICENSES` packages their OFL texts.
12. `--check` runs layout checks across source and every valid `lang/<tag>/`; `--preview --lang <TAG>` renders the requested language and rejects invalid/failed tags; Keiko `setting language <tag>` boots in the requested language.
13. **Slice 4 (Authoring CLI):** `author/profile.ron` `translations.<tag>` loads guidance, glossary and per-language lint rules; source rules stay source-only; `unmei author translate` (`<SCENE_ID>`, `--meta`, `-i`, `--status`, `--dry-run`) enforces placeholder and lint gates with retries, writes atomically only on pass, and never touches Decisions.
14. fmt, Clippy with warnings denied, workspace tests, invariant checks (engine stays Bevy-free, LF endings, license equality) and docs checks pass.

## 15. Out of scope

RTL UI mirroring; translating NPC decision configs (L11); per-occurrence duplicate-line overrides; translating scene ids in v1; ICU pluralization or gender rules; translation providers other than NanoGPT; runtime font downloads; and changes to `SaveFile` or `SAVE_VERSION`.
