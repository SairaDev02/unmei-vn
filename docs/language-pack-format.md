---
title: Language pack format reference
summary: The lang/<tag>/ format and fields — tags, translations, copy overrides, values, completeness, stale entries and caps.
keywords:
  - content-pack
  - pack-validation
  - authoring-cli
  - presentation-surface
  - diagnostics
  - settings-file
---
# Language pack format reference

A pack translates its interface and content with an optional `lang/` folder beside `pack.ron`: one `lang/<tag>/` folder per language, plus the pack's source language. This page is the author reference for that format. The rules and their reasons are owned by [the language-pack spec](language-pack-spec.md).

With no `lang/` folder, a pack behaves exactly as it did before language packs existed and Settings shows no Language row. Each `lang/<tag>/` loads and validates independently: an error drops that one language, logs why and leaves the other languages, the source language and the other plugin kinds untouched. A valid partial language is offered and displays its source-language text for missing entries.

## 1. The folder and files

`pack.ron` gives the source language in its optional `language` field, which defaults to `"en-US"`. An invalid tag is a `pack.manifest` error.

Every language tag, in `pack.ron`, a `lang/<tag>/` folder name and CLI flags, uses one of four canonical ASCII forms:

| Form | Example |
| --- | --- |
| `ll` — two lowercase letters | `ja`, `es` |
| `ll-RR` — two lowercase letters, hyphen, two uppercase letters | `en-US`, `pt-BR` |
| `ll-Ssss` — two lowercase letters, hyphen, uppercase letter and three lowercase letters | `zh-Hans`, `zh-Hant` |
| `ll-Ssss-RR` — all three subtags in canonical casing | `zh-Hans-CN` |

Translations live in `lang/<tag>/`:

| Path | Required | Holds |
| --- | --- | --- |
| `lang/<tag>/lang.ron` | yes | `format_version: 1`, the language's display `name` and the optional `pack_name`, `tagline`, `speakers`, `values` and `copy` maps. |
| `lang/<tag>/scenes/<scene_id>.ron` | no | Optional `say` and `choices` maps for one loaded scene. |

A `lang/<tag>/` folder without `lang.ron` is `lang.file.read`. A subfolder whose name is outside the tag grammar is `lang.tag.invalid`, and a subfolder whose tag equals the pack's source language is `lang.tag.duplicate-source`. A non-directory entry directly under `lang/` is `lang.file.read`. Any file outside `lang.ron` and `scenes/*.ron` is `lang.parse`.

`lang.ron` must declare `format_version: 1` (`lang.version` otherwise). Its `name` is required and must not be blank, because Settings shows it as the language's name. `pack_name` is optional and must not be blank when set. `tagline` is optional and follows `pack.ron`'s single-line printable-character rule. Unknown fields, a non-UTF-8 file and invalid RON are `lang.parse`.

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

Each cap is an error (`lang.cap`) whose limit is inclusive, so a value at the limit passes and the next value fails:

| Cap | Limit |
| --- | --- |
| Language folders in `lang/` | 64 |
| Files in one `lang/<tag>/` | 256 |
| One file | 1 MiB |
| All files in one `lang/<tag>/` together | 16 MiB |
| One `copy` override | 512 Unicode scalar values |
| Entries in `speakers` | 256 |
| State keys in `values` | 256 |
| Value entries per state key in `values` | 256 |

Every path under `lang/` stays inside its folder: `..`, an absolute path and a symlink that escapes are `lang.path.escape` before any file is read.

## 2. Content keys, speakers, values and placeholders

- **Say-lines (`say`).** Each entry is keyed by `(speaker, source_text)`, matching the `Line::Say` as authored in `scenes/<scene_id>.unmei` before interpolation. Two identical `(speaker, source_text)` pairs in one scene share one translation.
- **Choices (`choices`).** Each entry is keyed by an authored option text, matching `Line::Choice`. Identical option texts within one scene share one translation.
- **Metadata (`pack_name`, `tagline`).** `pack_name` replaces the manifest's name in the title wordmark and the Backlog heading. `tagline` replaces the manifest's tagline on the title.
- **Speakers (`speakers`).** Keys match speakers by the engine's speaker match: an NPC id or display name ignoring case, or a non-NPC speaker's raw source text. Two keys that resolve to one speaker are `lang.parse`, and a `"Narrator"` key is `lang.parse`, because narration has no name tab. A translated speaker renders on dialogue name tabs, Backlog say entries, `play.deciding`'s `{npc}` value and `backlog.decided`'s `{npc}` value.
- **State string values (`values`).** Entries are grouped by declared state key, then by the `String` state value. A state key not declared as a `String` in `state.ron` is `lang.stale` and is ignored at runtime. When a say-line interpolates `{var}` whose runtime value is a string, the translation maps that value when present and otherwise uses the value as set. Numbers and booleans always render as set.
- **Placeholders.** Every translated say-line and `copy` override must carry the exact set of `{var}` placeholders of its source, though their order may differ; a missing, added or malformed placeholder is `lang.placeholder`. Choice text does not interpolate placeholders.
- **Untranslated content.** Scene ids in Timeline, Continue, Contents headings and Backlog stay as authored. NPC decision instructions and criteria are never translated.

## 3. Interface copy and precedence

Unmei ships complete built-in interface copy tables for `en-US`, `ja`, `zh-Hans` and `es`. Looking up a built-in table for a tag tries the exact tag, then the tag without its region subtag (`zh-Hans-CN` to `zh-Hans`, `ja-JP` to `ja`), then the base language when a table exists, and finally `en-US`.

The precedence of one copy key `id` is:

- **Source language active:** the pack's `ui/plugin.ron` `copy[id]`, then the built-in table for the source tag, then `en-US`.
- **Translation `<tag>` active:** `lang/<tag>/lang.ron` `copy[id]`, then the built-in table for `<tag>`, then `en-US`. A UI plugin's source-language copy override is never shown under a translation.

A `lang.ron` `copy` entry must name a key in `unmei_engine::copy::KEYS` (`lang.copy.unknown`), stay within 512 Unicode scalar values (`lang.cap`) and preserve the key's exact placeholder set (`lang.placeholder`).

## 4. Completeness, partial display and stale entries

A pack's translatable entries are its `pack_name`, its `tagline` when the manifest sets one, every distinct say-line key across loaded scenes, every distinct choice key across loaded scenes, and every distinct non-`Narrator` speaker across loaded scenes. A language is **complete** when every one of those entries has a non-empty translation and **partial** otherwise. `values` and `copy` overrides do not affect completeness.

A complete language displays its `name` in Settings. A partial language displays the copy key `settings.language.partial`, `"{name} · Partial ({percent}%)"`, where the percentage is rounded down and capped at `99` so an incomplete translation never shows `100%`. A partial language reports one `lang.partial` warning. Missing entries render the source-language text at runtime.

An entry is **stale** when its scene file names no loaded scene, its `(speaker, source_text)` or `source_text` matches no line in that scene, its `speakers` key matches no speaker used in any scene, its `tagline` is set when `pack.ron` has no tagline, or its `values` state key is missing or not a string in `state.ron`. Stale entries are never shown and each produces a `lang.stale` warning.

## 5. Settings, live switching and fallback faces

The Language control (`settings.language`) sits in the Play group of Settings, after Text speed and before Auto. It is hidden when the pack has no valid `lang/<tag>/` translations. Otherwise it cycles through the source language and every valid `lang/<tag>/` in ascending tag order, matching the Text speed control's interaction. A translation requires `settings.language` on the `settings` and `title-settings` surfaces; a single-language pack does not.

The chosen tag is stored as the optional `play.language` field in `<pack-dir>.settings.ron`; `None` selects the source language and is omitted from the file. A stored tag that is not the source language or a valid translation falls back to the source language with one warning and is left untouched on disk until the player saves Settings.

Changing the language re-renders every mounted surface — dialogue, choices, speaker names, `play.deciding`, menu copy, title wordmark and tagline, and the whole Backlog — on the next sync without moving the runner, the reveal progress, the auto dwell or the read log. The Backlog stores source keys and the captured `{var}` values of each say-line, not rendered strings, so its whole history changes with the setting. `Wait`, `SaveFile` and `SAVE_VERSION` do not change.

The player embeds Regular-weight Noto fallback faces for extended Latin, Greek, Cyrillic, Vietnamese, Japanese, Simplified Chinese, Traditional Chinese, Korean, Thai, Devanagari and Arabic. The bundled IBM Plex Sans and Fira Mono faces, and any UI plugin shipped faces, stay primary; the Noto faces resolve only missing codepoints, deterministically and without OS fonts. Layout stays left to right; right-to-left mirroring is out of scope.

## 6. Rule ids

Each rule id joins the [check's rule-id table](check-preview-spec.md#4-rule-ids-c3). Errors fail `--check`; `lang.partial` and `lang.stale` are warnings.

| Rule | Severity | Meaning |
| --- | --- | --- |
| `lang.file.read` | error | Unreadable `lang/` or `lang/<tag>/` file, non-directory directly under `lang/`, or a `lang/<tag>/` folder without `lang.ron`. |
| `lang.parse` | error | Invalid RON, non-UTF-8 bytes, unknown field, blank `name` or `pack_name`, stray file, duplicate resolved speaker key or `Narrator` in `speakers`. |
| `lang.version` | error | A `format_version` other than `1`. |
| `lang.path.escape` | error | A path or symlink leaving `lang/` or `lang/<tag>/`. |
| `lang.cap` | error | A cap in section 1 exceeded. |
| `lang.tag.invalid` | error | A `lang/<tag>/` folder name outside the canonical tag grammar. |
| `lang.tag.duplicate-source` | error | A `lang/<tag>/` folder whose tag equals the pack's source language. |
| `lang.copy.unknown` | error | A `copy` key that names no copy key. |
| `lang.placeholder` | error | A translated say-line or `copy` override with missing, extra or malformed placeholders. |
| `lang.partial` | warning | One summary warning per valid partial language, with translated/total counts and percentage. |
| `lang.stale` | warning | One warning per stale scene file, say-line, choice, speaker, tagline or state-value key. |

## 7. Check, preview and Keiko

- **`--check`.** `unmei-play <pack-dir> --check` loads and validates every `lang/<tag>/` after the pack and reports every `lang.*` finding. It runs the player's layout checks over the source language and every valid `lang/<tag>/`, so expanded or CJK text that overflows a surface or loses contrast fails the check. A `lang.partial`, `lang.stale` or per-language `author.lint.*` finding is a warning.
- **`--preview --lang`.** `unmei-play [PACK_DIR] --preview DIR [--lang TAG]` renders the requested language, defaulting to the pack's source language. `TAG` may be the source language or any valid `lang/<tag>/`; an invalid, absent or failed tag exits `1` with one `keiko.case.reference` diagnostic naming the tag and writes no frame. The preview draws with the embedded Noto fallback faces, so CJK text renders headlessly without OS fonts.
- **Keiko.** A case sets a language with the header `setting language <tag>`; `settings.language` is the Settings control id.

## 8. Showcase pack

The repository's dedicated multi-language showcase pack is [`examples/language-pack-showcase/`](../examples/language-pack-showcase/). It ships:

- a complete `lang/ja/` translation with CJK text, translated speakers, `values`, `copy` overrides and both scenes;
- a partial `lang/es/` translation that translates some entries and leaves the rest to fall back to the source text.

It exercises live switching, Backlog re-rendering, Noto fallback rendering, `--check` and `--preview --lang`. Its check output is zero errors and one `lang.partial` warning for `es`. The demo pack `examples/demo-pack/` stays single-language.

## 9. Authoring translations

`author/profile.ron` keeps `format_version: 1` and may add a `translations` map keyed by a canonical tag from section 1. Each entry holds an optional `file` inside `author/` or inline `text`, not both, an optional `glossary` map from source term to target term and optional `rules` using the authoring profile's rule kinds except `speakers`. Top-level profile rules stay source-language-only; `translations.<tag>.rules` lint `lang/<tag>/scenes/*.ron` in `--check` and gate translation drafting. See [the authoring profile spec](authoring-profile-spec.md) and [language-pack spec §11](language-pack-spec.md#11-translation-guidance-and-unmei-author-translate-a2-a4-l10-l11).

The CLI drafts and checks translations with:

```text
unmei author translate <SCENE_ID> --lang <TAG> [--all] [-i|--interactive] [--brief TEXT | --brief-file FILE] [--pack DIR] [--model MODEL] [--base-url URL] [--dry-run]
unmei author translate --meta --lang <TAG> [--all] [-i|--interactive] [--brief TEXT | --brief-file FILE] [--pack DIR] [--model MODEL] [--base-url URL] [--dry-run]
unmei author translate --status [--lang TAG] [--pack DIR]
```

`--status` reports each language's completeness, missing entries and stale entries without calling the provider. Without `--all`, the command drafts missing and stale entries only. The validation gate checks RON structure, previews and placeholder rules, copy-key cap and placeholder rules for `--meta`, and the language's own lint rules, retrying up to 3 attempts before failing with nothing written. On success it writes the target file atomically after confirming the on-disk content is unchanged. `-i` walks each entry in order, accepting, discarding, collecting feedback for a re-draft or accepting the rest of a valid batch.
