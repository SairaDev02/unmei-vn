---
title: Authoring profile — build-ready spec
summary: The build-ready spec for a pack's authoring profile, covering the author/ folder, style guide and voices, lint rules, drafting and the check.
keywords:
  - authoring-cli
  - content-pack
  - pack-validation
  - diagnostics
  - agent-tooling
---
# Authoring profile — build-ready spec

**Status (2026-12-12).** **Built** (2026-12-13): the engine module, the draft integration, the check's rules, the demo pack's profile and the amendments §10 lists all ship, and every §11 rule passes. This page turns the accepted [plugin family requirements](plugin-family.md#6-authoring-profile) A1–A6 into a build-ready spec. The decisions marked *decided 2026-12-12* come from the maintainer's requirements review on [issue #13](https://github.com/SairaDev02/unmei-vn/issues/13). *(Amended 2026-12-13: the maintainer's review of the spec, before the build, adds `whole_words`, `in_check` and the `apostrophe` setting, lets a key name an NPC by its display name, makes the speaker match its own engine piece and records the line-length limit; each change is marked in place.)* *(Amended 2026-12-13, with the build: every §11 rule passes, and the pages §10 names carry their amendments.)* *(Amended 2026-12-19, with the translation profile build: the profile gains `translations` for per-language guidance, glossaries and lint rules, per [language-pack spec §11](language-pack-spec.md#11-translation-guidance-and-unmei-author-translate-a2-a4-l10-l11).)*

**What this spec covers.** A pack's optional `author/` folder: the style guide and per-speaker voices sent to the authoring model on every draft, and the lint rules that reject a drafted line and warn about a hand-written one. Translation guidance (A2's last item) waits for the language-pack spec, which has a reader for it (*decided 2026-12-12*).

**One slice.** The build ships in one slice: the engine module (§4), the draft integration (§5), the check's rules (§6), the demo pack's profile and the docs (§9). Done when §11's rules pass (*decided 2026-12-12*).

---

## 1. The folder and the profile (A1)

- **`author/` is optional.** A pack without it drafts exactly as today, glossary included, and the check reports nothing for it. `pack.ron` gains no field.
- **`author/profile.ron`** is the profile's one manifest. A present `author/` folder without it is `author.file.read`.
- **Format version 1.** The profile states `format_version: 1`, matched exactly. Any other value is `author.version`. Additive fields keep version 1, and removing or redefining one bumps it, as for the UI plugin ([UI plugin spec §2](ui-plugin-spec.md#2-the-plugin-folder-r11-r27-g1)).
- **Translation guidance.** *(Amended 2026-12-19.)* The profile gains an optional `translations` map keyed by a canonical BCP 47 tag from [language-pack spec §1](language-pack-spec.md#1-source-language-tags-and-the-folder-f1-f2-f3-l3-l6). Each entry holds optional `file` (a Markdown file inside `author/`, confined like every path the profile names) or inline `text`, at most one, optional `glossary` (source term to target term) and optional `rules` using §3's rule kinds except `speakers`, which is `author.rule.invalid`. Top-level `rules` stay source-language-only. `translations.<tag>.rules` gate translation drafting and emit `author.lint.*` warnings over `lang/<tag>/scenes/*.ron` in `--check` ([language-pack spec §11](language-pack-spec.md#11-translation-guidance-and-unmei-author-translate-a2-a4-l10-l11)).
- **Unchanged neighbours.** `pack.glossary.md` stays the home for terms and `unmei.author.ron` the home for the provider and model.

```ron
(
    format_version: 1,
    style_guide: "style.md",
    voices: {
        "ace": (file: "voices/ace.md", samples: ["...Fine. Don't talk."]),
        "Teacher": (text: "Clipped and formal. Never uses first names."),
    },
    rules: [
        (kind: "max_length", max: 160),
        (kind: "banned", words: ["okay"], case_sensitive: false, whole_words: true),
        (kind: "speakers", allowed: ["ace"], scenes: ["first_meeting"]),
        (kind: "punctuation", ellipsis: "three_dots", dash: "em", quotes: "curly", apostrophe: "straight"),
        (kind: "max_length", max: 60, speakers: ["Narrator"], in_check: false),
        (kind: "pattern", regex: "!{2,}", message: "One exclamation mark at most."),
    ],
)
```

A field the format does not accept, a file that is not UTF-8 and invalid RON are `author.parse`. Every field but `format_version` is optional.

## 2. The style guide and voices (A2)

*Decided 2026-12-12: the prose lives in Markdown files beside the profile, and the profile owns speaker voices.*

- **The style guide** is the Markdown file `style_guide` names inside `author/`: voice, register, tense, point of view and prose rules for the whole pack. It is sent on every draft.
- **A voice** describes how one speaker talks. It gives exactly one of `file`, a Markdown file inside `author/`, or `text`, an inline string. Both or neither is `author.parse`. It may add `samples`, example say-line texts.
- **The voice key** follows the **speaker match** that [S8](plugin-family.md#3-stage-plugin) and U7 define for the family. A say-line's speaker resolves to the NPC whose `npcs/<id>.ron` `name` equals it, else the NPC whose id equals it, ignoring case. A key resolves the same way: to the NPC whose id or `name` it equals, ignoring case, and otherwise it stands for the raw speaker text. A key applies to a line when both resolve to the same NPC, or, with no NPC, when the key equals the raw speaker text, ignoring case. So `ace` and `Ace Tanaka` both key the NPC `ace` whose `name` is `Ace Tanaka`, and `Narrator` and one-off speakers such as `Teacher` can have a voice. Two voice keys that resolve to the same speaker are `author.parse`. *(Amended 2026-12-13: a key may name an NPC by its display name.)*
- **The speaker match is its own engine piece**, not part of the profile module. The profile is its first user, and the stage plugin and speaker style reuse it rather than restating S8. *(Added 2026-12-13.)*
- **Voices leave the glossary.** `pack.glossary.md` keeps terms only. Nothing enforces that, and a pack without a profile still sends its glossary as before.
- **An unmatched key** is a key no say-line's speaker matches in any scene: `author.voice.unmatched`, a warning (§6). The draft still sends it, so a voice may be written ahead of its scenes.

## 3. Lint rules (A5)

Each rule has a `kind`, its kind's fields, two optional filters and an optional scope. `speakers` limits it to lines whose speaker matches one of the listed keys, by §2's match. `scenes` limits it to the listed scene ids. `in_check`, default `true`, set to `false` makes the rule shape drafts only: the draft prompt and gate use it, and `--check` does not lint hand-written lines with it, though it still validates the rule (*amended 2026-12-13*). A rule applies to a say-line's text, never its speaker, except the `speakers` kind. A break is one finding per rule per line.

| Kind | Fields | A line breaks it when |
|---|---|---|
| `max_length` | `max`, at least 1 | Its text holds more than `max` Unicode scalar values. A combining mark counts as one. |
| `banned` | `words`, at least one entry; `case_sensitive`, default `false`; `whole_words`, default `true` | An entry occurs in the text. With `whole_words`, only at Unicode word boundaries: `okay` matches `Okay,` but not `okayish`. With `whole_words: false`, anywhere, as a substring. A multi-word entry is one phrase. |
| `speakers` | `allowed`, a list of speaker keys | Its speaker is neither `Narrator` nor matched by an `allowed` key. |
| `punctuation` | `ellipsis`, `dash`, `quotes`, `apostrophe`, at least one | It uses a form other than the one set (below). |
| `pattern` | `regex`; `message`, at most 200 characters | The regex matches anywhere in the text. The `message` is the finding's message. |

**Languages without spaces between words** (*amended 2026-12-13*). Unicode word boundaries treat a run of Chinese or Japanese characters as one word, so a banned word inside such a run never matches with `whole_words`. Such a pack sets `whole_words: false`. `max_length` counts scalar values, not display width, so a line of full-width characters fills about twice the room a line of Latin letters does; the rule is a character budget, not a fit test.

**What the boundary is** (*amended 2026-12-14*). The build treats letters, digits, `_`, an apostrophe and a combining mark as one word's characters, so a contraction and a composed letter stay whole. A mark outside the Latin blocks — Devanagari, Hebrew, Arabic — reads as a boundary, and an apostrophe after a word ends it, so `okay'` does not match `okay`. A pack that depends on either sets `whole_words: false`.

**Punctuation forms** (*decided 2026-12-12*). Each setting names the one allowed form and forbids the others:

| Setting | Forms | What each form forbids |
|---|---|---|
| `ellipsis` | `three_dots`, `character` | `three_dots` forbids `…`. `character` forbids a run of three or more `.`. |
| `dash` | `em`, `spaced_en`, `double_hyphen` | Each forbids the other two: `—`, ` – ` and `--`. |
| `quotes` | `straight`, `curly` | Double quotation marks only. `straight` forbids `“ ”`. `curly` forbids `"`. |
| `apostrophe` | `straight`, `curly` | Apostrophes, and single quotation marks, which share their characters. `straight` forbids `’ ‘`. `curly` forbids `'`. |

*(Amended 2026-12-13: `quotes` covered single marks and apostrophes too, so `curly` flagged every straight-typed contraction; `apostrophe` now sets them apart.)*

**Regex.** A `pattern` compiles with the `regex` crate, whose matching is linear in the text, so no pattern can hang the check (*decided 2026-12-12*). It is a direct engine dependency. A regex that fails to compile is `author.rule.invalid`; one over §7's regex caps is `author.cap`.

**Invalid rules** are `author.rule.invalid`: an unknown `kind`, a field outside its kind, `max: 0`, an empty `words` or `allowed`, a `punctuation` with no setting, a `pattern` without `regex` or `message`, with an empty `regex` or a blank `message`, and a `scenes` entry that names no scene in the pack. A `speakers` filter or `allowed` key that matches no speaker is no finding. A profile whose rule is invalid fails to load, so no command drafts over it. Rules inside `translations.<tag>.rules` have the same fields, filters, validation and `in_check` scope, except the `speakers` kind, which is `author.rule.invalid` ([language-pack spec §11](language-pack-spec.md#11-translation-guidance-and-unmei-author-translate-a2-a4-l10-l11)).

**No suppression.** No comment or syntax silences a rule for one line (*decided 2026-12-12*). In the check a break is a warning and never fails the pack. A rule meant only to shape drafts sets `in_check: false` (*amended 2026-12-13*).

## 4. Where the profile is read (A3, A6)

*Decided 2026-12-12: one Bevy-free engine module owns the profile.*

- **The engine module** reads `author/`, validates the profile, resolves voices and evaluates rules. The engine stays free of Bevy ([architecture § Crate boundaries](architecture.md#crate-boundaries-and-invariants)). The author CLI and the player's `--check` both call it, so a rule means the same in both.
- **Not part of `load_pack`.** The profile has its own entry point. The player's boot, Keiko's takes and `--preview` never read `author/`.
- **`unmei author draft`** reads the profile before any provider call. When it has an error finding, the command prints every finding as the check displays it and exits 1, writing nothing (A3). `--list` does not read the profile.
- **`unmei author npc`** does not read `author/`. It keeps the glossary only (A6).

## 5. Drafting (A2, A4)

This amends [drafting §3](author-cli-drafting.md#3-context-assembly-what-the-model-sees) and [§4](author-cli-drafting.md#4-validation-gate-before-any-write) when the build merges.

- **What the model sees** (*decided 2026-12-12*). With a valid profile, the context adds the style guide, every voice with its samples, and every rule that applies to the target scene, restated as plain instructions. That lets the model avoid a break before the gate catches it. The wording is the build's experimentation space, as drafting §3 says.
- **The gate gains a lint step** between Layer 1 (say-lines only) and Layer 2 (the shared loader). It judges only the say-lines the model produced, against each rule whose filters match the line and the target scene (*decided 2026-12-12*). Hand-written lines elsewhere in the scene never block a draft.
- **A break is a rejection.** Each break is one correction naming the rule id, the drafted line's number in the run and the rule's message. It spends one of the three attempts, through the existing [attempt seam](author-cli-drafting.md#10-attempt-seam-and-retry-ownership--decided-design-2026-10-14).
- **Speaker latitude narrows.** A `speakers` rule that applies to the target scene adds to drafting §7's latitude: a drafted speaker must pass both.
- **Interactive mode** runs the same gate on every regeneration.

## 6. The check (A3, A4, C3)

- **`--check` reads the profile** with §4's module after loading the pack. Its findings join the pack's, in the [check's order](check-preview-spec.md#3-loading-reports-everything-c2-first-bullet).
- **Profile errors** fail the check with exit 1, as any error does ([check and preview §8](check-preview-spec.md#8-output-and-exit-codes-c3)).
- **Lint runs only on a valid profile.** With any `author.*` error, no rule is evaluated and no voice is matched, so nothing is guessed.
- **Lint judges every say-line** of every scene that parsed, Narrator's included, as a warning, with every rule but those set `in_check: false`. Its file is the scene file and its path is `line <n>`.
- **Unmatched voices** are warnings on `author/profile.ron`, with the path `voices.<key>`.

## 7. Confinement and caps

- **Confinement.** Every path the profile names is relative, contains no `..` and resolves inside `author/` after symlinks are followed. The `author/` folder itself must resolve inside the pack. A path that fails is `author.path.escape`, checked before any read, as [UI plugin spec §7](ui-plugin-spec.md#7-confinement-and-caps-r13) does for `ui/`.
- **Caps.** Each is an error, `author.cap`, naming the cap and the value found. The folder walk stops past the file cap. Raising a cap is additive; lowering one bumps the format version. *(Amended 2026-12-14: the compiled-size cap names the cap and its limit, because the crate reports the limit it enforced rather than the size the program reached; the other seven caps name the value found.)*

  | Cap | Limit |
  |---|---|
  | Files in `author/` | 64 |
  | One file | 256 KiB |
  | All files | 1 MiB |
  | Voices | 128 |
  | Samples in one voice | 16 |
  | Rules | 128 |
  | Translations | 64 |
  | Glossary entries in one translation | 512 |
  | Rules in one translation | 128 |
  | Entries in one `words` or `allowed` list | 512 |
  | One `regex` | 256 characters, and a compiled size of at most 1 MiB |

- **No network.** The profile names no URL, and reading it opens no connection.

## 8. Rule ids

The build adds these ids to the [rule-id table](check-preview-spec.md#4-rule-ids-c3) and as constants beside the others.

| Id | Severity | Covers |
|---|---|---|
| `author.file.read` | error | An `author/` file that cannot be read, including a folder with no `profile.ron`. |
| `author.parse` | error | Invalid RON, a file that is not UTF-8, an unknown field, and a voice with both or neither of `file` and `text`. |
| `author.version` | error | A `format_version` other than 1. |
| `author.path.escape` | error | §7's confinement. |
| `author.cap` | error | §7's caps. |
| `author.rule.invalid` | error | §3's invalid rules. |
| `author.voice.unmatched` | warning | §2's unmatched key. |
| `author.lint.length` | warning | A `max_length` break. |
| `author.lint.banned` | warning | A `banned` break. |
| `author.lint.speaker` | warning | A `speakers` break. |
| `author.lint.punctuation` | warning | A `punctuation` break. |
| `author.lint.pattern` | warning | A `pattern` break. |

In the draft gate the lint ids name rejections, not findings (§5).

For a `translations` entry, an invalid tag and an entry giving both `file` and `text` are `author.parse`; an escaping `file` is `author.path.escape`; a `speakers` rule is `author.rule.invalid`; and exceeding a translation cap is `author.cap` ([language-pack spec §11](language-pack-spec.md#11-translation-guidance-and-unmei-author-translate-a2-a4-l10-l11)).

## 9. Fixtures, the gate and the docs

- **Fixture packs.** Small packs beside the check fixtures, each with an `author/` that breaks one family: version, parse, path escape, a cap, invalid rules, an unmatched voice and each lint kind.
- **The demo pack's profile** (*decided 2026-12-12*). The demo pack ships `author/profile.ron` with a short style guide, Ace's voice (moved from `pack.glossary.md`) and one rule of each kind. `--check` over the demo pack reports no `author.*` finding.
- **The gate.** The check gate runs `--check --format json` over each fixture and the demo pack.
- **Docs.** The demo pack's `AGENT-GUIDE.md` gains a section on the profile. `GLOSSARY.md` § Authoring gains **authoring profile**, **voice** and **lint rule**.

## 10. Amendments

**On this page's merge**, each with a dated pointer here: [plugin family](plugin-family.md#6-authoring-profile) A2 (translation guidance moves to the language-pack spec) and §9's authoring-profile items (settled here). The [contract map](architecture.md#contract-map) gains this page's row, marked not built.

**On the build's merge**, because they describe built behavior: [drafting §3 and §4](author-cli-drafting.md#3-context-assembly-what-the-model-sees) (§5); [Pack layout](content-format.md#2-pack-layout) (the optional `author/`); [check and preview §4](check-preview-spec.md#4-rule-ids-c3) (§8's ids); [Crate boundaries](architecture.md#crate-boundaries-and-invariants) (the engine module and its `regex` dependency); and the contract map's row, which drops "not built". *(Amended 2026-12-13: the build made each of these, and every page names the date it did.)*

**On slice 4's merge** (2026-12-19): §1, §3, §7 and §8 describe the profile's built `translations` field, its per-language guidance, glossary and lint rules, and their caps; [language-pack spec §11](language-pack-spec.md#11-translation-guidance-and-unmei-author-translate-a2-a4-l10-l11) owns the translation feature and its command.

## 11. Validation rules (the build's test list)

1. A pack without `author/` drafts with today's prompt and gate, and the check reports no `author.*` finding.
2. Each §8 error id has a fixture that `--check --format json` reports with its file, path, rule and severity, and exits 1.
3. Each cap is tested at its limit and one over.
4. A path with `..`, an absolute path and a symlink out of `author/` are each `author.path.escape`, before any read.
5. A voice applies by NPC `name`, by NPC id ignoring case, and by raw speaker text for a speaker with no NPC, `Narrator` included. A key naming an NPC's `name` applies to that NPC's lines, and two keys resolving to one speaker are `author.parse`. The speaker match has its own tests, apart from the profile's.
6. An unmatched voice key is one `author.voice.unmatched` warning, and the check exits 0 on warnings alone.
7. Each lint kind reports a hand-written break as its `author.lint.*` warning at the scene file and `line <n>`, honouring `speakers` and `scenes` filters. A rule set `in_check: false` reports nothing in the check but still rejects a drafted line.
8. `max_length` counts scalar values. `banned` matches at word boundaries and ignores case unless `case_sensitive: true`, and with `whole_words: false` matches a substring, inside a run of Japanese text included. Each punctuation form forbids exactly §3's table, and `quotes` and `apostrophe` are judged apart.
9. A `pattern` that fails to compile is `author.rule.invalid`, and one over the regex caps is `author.cap`. A pathological pattern over a long line finishes in linear time.
10. With any `author.*` error, the check reports no lint and no unmatched voice.
11. The draft prompt carries the style guide, every voice and its samples, and the rules that apply to the target scene.
12. A drafted line that breaks a rule is a correction naming the rule id, its line in the run and the message, and spends one attempt. A hand-written break outside the run does not block the draft.
13. A `speakers` rule rejects a drafted speaker that drafting §7's latitude allows.
14. `unmei author draft` over an invalid profile prints its findings, exits 1, makes no provider call and writes nothing. `--list` and `unmei author npc` ignore `author/`.
15. The player's boot, a Keiko take and `--preview` never read `author/`.
16. The demo pack passes `--check` with no `author.*` finding.
17. fmt, Clippy with warnings denied, the workspace tests, the invariant checks (the engine still pulls no Bevy package) and the docs checks pass.

## 12. Out of scope

Translation guidance and translation drafting (language packs); lint suppression; lint of NPC decision configs (A6); a lint rule on space before punctuation; required-match patterns; a CLI command of its own for the profile; reading `author/` at boot.
