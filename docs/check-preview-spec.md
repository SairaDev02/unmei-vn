---
title: Pack-wide check and preview — build-ready spec
summary: The build-ready spec for unmei-play --check and --preview, covering findings, all-at-once loading, rule ids, asset and flow rules and the preview.
keywords:
  - pack-validation
  - diagnostics
  - content-pack
  - presentation-surface
  - verification
  - agent-tooling
---
# Pack-wide check and preview — build-ready spec

**Status (2026-11-20).** Both slices are **built**, on the integration branch `spec/91-check-preview`. This page turns the accepted [plugin family requirements](plugin-family.md#5-pack-wide-check-and-preview) C1–C7 into a build-ready spec, as the [Keiko spec](keiko-spec.md) §11 and §12 amended them. The decisions below were settled with the maintainer on 2026-11-19 and are recorded where they apply. Each section names the requirement it implements. When this page and the requirements disagree, the requirements win and this page is wrong.

**What this spec covers.** Today's pack content only. No plugin kind exists yet, so the check runs no plugin rules and the preview renders today's surfaces. Each later kind's spec adds its rules and surfaces through the shapes defined here (C2's third bullet). The plugin-folder loader, G1 in the [readiness audit](plugin-readiness.md#2-shared-groundwork), is deferred to the first plugin-kind spec, which has a real folder to load (*decided 2026-11-19*). This spec builds G2, the diagnostics model.

**Slices.** The build ships in two slices. Each slice is complete and mergeable on its own (*decided 2026-11-19*).

| Slice | Contents | Done when |
|---|---|---|
| 1 | Commands (§1), findings (§2), all-at-once loading (§3), rule ids (§4), assets (§5), flow lint (§6), cases (§7), output (§8), the check's gate and docs (§11). | §13's slice-1 rules pass. |
| 2 | The preview (§9) and its gate and docs (§11). | §13's slice-2 rules pass. |

---

## 1. Commands (C1)

The launch grammar in [`app/src/launch/mod.rs`](../app/src/launch/mod.rs) gains these forms:

```text
unmei-play [PACK_DIR] --check [--format text|json]
unmei-play [PACK_DIR] --preview DIR [--scene ID | --at SCENE:LINE] [--state FILE] [--pick N,N,...] [--lang TAG] [--format text|json]
```

- **One mode per invocation.** `--check` and `--preview` join Keiko's group of modes ([Keiko spec §1](keiko-spec.md#1-commands-k3-k27)). Two modes together are a usage error.
- **Modifiers.** `--format` is valid with both. `--scene`, `--at`, `--state`, `--pick` and `--lang` are valid only with `--preview`, and `--scene` and `--at` exclude each other. `--dev` is a usage error alongside either mode. *(Amended 2026-12-19, with the language-pack slice 3 build: `--lang TAG` joins the preview's modifiers, per [language-pack spec §10](language-pack-spec.md#10---check---preview-and-keiko-c1c5).)*
- **`PACK_DIR`.** It resolves exactly as for play, including the default `demo-pack` beside the executable ([`app/src/launch/pack.rs`](../app/src/launch/pack.rs)).
- **`DIR`.** The preview's output folder. It is created when missing. A `DIR` inside the pack folder is a usage error, so a preview never writes into the pack it reads.
- **No window, no sidecars.** Neither mode opens a window, and neither reads or writes the pack's sidecars (slots, read log, settings, log) or the user's credential file. The preview's takes run in Keiko's sandbox ([Keiko spec §4.2](keiko-spec.md#42-the-sandbox-k17)).

The author CLI keeps its write-time validation and gains no check command (C1).

## 2. Findings (G2)

*Decided 2026-11-19: Keiko's finding shape becomes the one diagnostic shape of the engine, with a severity, and replaces `LoadError` and `Warning`.*

- **One type.** `Finding` moves from `unmei_engine::keiko` to a new engine module, `unmei_engine::finding`. `unmei_engine::keiko` re-exports it, so Keiko's code and its JSON keep their shape. It gains one field:

  | Field | Content |
  |---|---|
  | `file` | The pack-relative file, such as `scenes/reunion.unmei`, `npcs/ace.ron` or `tests/opening.keiko`. |
  | `path` | Where inside the file: `line <n>` for a line, a dotted RON path such as `decisions.greet.fallback` when the rule knows one, or an empty string for the file as a whole. |
  | `rule` | One id from §4, or a Keiko id. |
  | `severity` | `error` or `warning`. |
  | `message` | The human-readable detail. |

- **`load_pack` returns findings.** Its signature becomes `load_pack(root) -> Result<LoadedPack, Vec<Finding>>`, and `LoadedPack.warnings` becomes `Vec<Finding>`. Every finding in the `Err` list has severity `error`, and every finding in `warnings` has severity `warning`. `LoadError` and `Warning` are removed. This changes the public API of the published `unmei-engine` crate, which a 0.x minor release (0.3.0) allows.
- **The parser speaks findings too.** `Parser::parse` returns `Result<Scene, Finding>`, with `path` set to `line <n>`.
- **The text people already read is unchanged.** A finding displays as `file:line: message` when its path is `line <n>`, as `file: path: message` for another path, and as `file: message` for an empty path. That keeps every message the error screen, the session log and the author CLI's corrections show today byte-identical. The CLI's NPC staging filter matches loader content diagnostics as before ([author-cli §9](author-cli.md#9-staged-pack-validation--decided-design-2026-10-14)).
- **Keiko's findings are errors.** A Keiko finding built by `Finding::new` or `Finding::at_line` has severity `error`. No Keiko JSON output gains the `severity` field. The check's output adds it (§8).

## 3. Loading reports everything (C2, first bullet)

*Decided 2026-11-19: loading keeps going past a broken manifest or state file, and each scene file still reports its first syntax error.*

- **No early return.** `load_pack` no longer returns when `pack.ron` or `state.ron` cannot be read or decoded ([`engine/src/pack/mod.rs`](../engine/src/pack/mod.rs)). It records the finding and goes on to read and parse every scene and NPC file.
- **Rules that need a missing input are skipped, not guessed.** Without a decoded `state.ron`, the rules that read the state vocabulary do not run: declared keys, kinds, `{var}` references, conditions and `state_keys`. Without a decoded `pack.ron`, the manifest rules do not run: the entry scene, the `scenes` list, the tagline and the backdrop id. Every other rule runs.
- **One syntax error per scene file.** The parser still stops at a file's first syntax error, because a broken block (`if`, `choice`) makes later errors in the same file unreliable. A scene that fails to parse is absent from the semantic pass, so a jump to it reports nothing more.
- **Deterministic order.** Findings are sorted by file, then by line (a finding with no line first), then by rule id, then by message. *(Amended 2026-11-20: path and severity are tie-breakers after those four keys, so a pack whose findings agree on all four still has one order.)*
- **Boot uses the same function.** The player's boot calls the same `load_pack`, so its error screen now lists every load error the check reports, instead of only the manifest or state error when one of those fails. It does not read a Keiko case, so a case finding appears only in the check. This is the one visible change to normal play in slice 1. *(Amended 2026-11-20.)*

## 4. Rule ids (C3)

Every finding the loader, the check and the preview produce carries one id from this table. The build adds the ids as constants in `unmei_engine::finding::rules`, beside Keiko's. Each of today's error and warning sites gets the id of its family. Adding an id is additive.

| Id | Severity | Covers |
|---|---|---|
| `pack.file.read` | error | A pack file or folder that cannot be read (`pack.ron`, `state.ron`, `scenes/`, `npcs/`, a scene or NPC file). |
| `pack.file.ron` | error | Invalid RON in `pack.ron`, `state.ron` or an NPC file, including a non-finite number in `state.ron`. |
| `pack.manifest` | error | The entry scene, the `scenes` list, the tagline's characters and the backdrop id. |
| `pack.manifest.unlisted` | warning | A loaded scene missing from a non-empty `scenes` list. |
| `pack.manifest.tagline-length` | warning | A tagline longer than the title column fits. |
| `pack.scene.syntax` | error | Every parser error: commands, arguments including an unknown sprite position, blocks, labels, literals and `{var}` syntax. |
| `pack.scene.target` | error | A `jump` or choice target that is neither a label in the scene nor a scene file. |
| `pack.scene.cycle` | error | A jump cycle with no say-line, `choice`, `decide` or `if` on it, or a `decide` whose every landing leads back to a `decide` with no say-line or `choice` on the way. |
| `pack.state` | error | An undeclared state key, a kind mismatch, an ordering operator on a non-number and a bare non-bool condition. |
| `pack.npc` | error | An NPC id that does not match its file stem, or a reserved id: `npcs/all.ron` fails to load with `all` reserved for `hide all`. |
| `pack.decision` | error | An unknown NPC or question, a missing landing label, a fallback outside the landing space and an undeclared `state_keys` entry. |
| `pack.decision.no-none` | warning | A `choice` decision with no `none` action. |
| `pack.asset.missing` | error | A referenced asset file that does not exist (§5). |
| `pack.asset.decode` | error | A referenced asset file the player cannot decode (§5). |
| `flow.unreachable-scene` | warning | §6. |
| `flow.unreachable-label` | warning | §6. |
| `flow.no-exit` | warning | §6. |
| `preview.state.unreachable` | warning | A preview fixture state this pack cannot reach (§9.2). |
| `author.file.read` | error | An `author/` file that cannot be read, including an `author/` folder with no `profile.ron` ([authoring profile spec §8](authoring-profile-spec.md#8-rule-ids)). |
| `author.parse` | error | Invalid RON, a file that is not UTF-8, a field the profile format does not accept, or a voice giving both or neither of `file` and `text` ([authoring profile spec §1](authoring-profile-spec.md#1-the-folder-and-the-profile-a1), [§2](authoring-profile-spec.md#2-the-style-guide-and-voices-a2)). |
| `author.version` | error | A profile `format_version` other than 1, matched exactly ([authoring profile spec §1](authoring-profile-spec.md#1-the-folder-and-the-profile-a1)). |
| `author.path.escape` | error | A path a profile names that is not relative and confined to `author/`: it names `..`, is absolute, or is a link out of the folder ([authoring profile spec §7](authoring-profile-spec.md#7-confinement-and-caps)). |
| `author.cap` | error | A profile cap exceeded: the files in `author/`, one file's size, the folder's total, the voices, the samples in one voice, the rules, the entries in one `words` or `allowed` list, or one `regex`'s characters or compiled size ([authoring profile spec §7](authoring-profile-spec.md#7-confinement-and-caps)). |
| `author.rule.invalid` | error | A lint rule this build cannot evaluate: an unknown `kind`, a field outside its kind, a `max` of 0 or none, an empty `words` or `allowed`, a `punctuation` with no setting or a setting that names no form, a `pattern` without `regex` or `message`, one whose `regex` does not compile or whose `message` holds more than 200 characters, or a `scenes` entry that names no scene in the pack ([authoring profile spec §3](authoring-profile-spec.md#3-lint-rules-a5)). |
| `author.voice.unmatched` | warning | A voice key that no say-line's speaker matches in any scene ([authoring profile spec §2](authoring-profile-spec.md#2-the-style-guide-and-voices-a2)). |
| `author.lint.length` | warning | A say-line holding more Unicode scalar values than a `max_length` rule allows ([authoring profile spec §3](authoring-profile-spec.md#3-lint-rules-a5)). |
| `author.lint.banned` | warning | A say-line carrying a `banned` rule's entry ([authoring profile spec §3](authoring-profile-spec.md#3-lint-rules-a5)). |
| `author.lint.speaker` | warning | A say-line whose speaker a `speakers` rule neither allows nor exempts as `Narrator` ([authoring profile spec §3](authoring-profile-spec.md#3-lint-rules-a5)). |
| `author.lint.punctuation` | warning | A say-line using a punctuation form its rule forbids ([authoring profile spec §3](authoring-profile-spec.md#3-lint-rules-a5)). |
| `author.lint.pattern` | warning | A say-line matching a `pattern` rule's expression, reported with the rule's `message` ([authoring profile spec §3](authoring-profile-spec.md#3-lint-rules-a5)). |
| `ui.file.read` | error | A plugin file that cannot be read, including a `ui/` folder with no `plugin.ron` ([UI plugin spec §2](ui-plugin-spec.md#2-the-plugin-folder-r11-r27-g1)). |
| `ui.parse` | error | Invalid RON, a file that is not UTF-8, or a field the format does not accept: an unknown property, a property the node kind does not take, a glyph over 8 characters, a `numbering` value the format does not name, or a `text_speed` outside the five steps ([UI plugin spec §8](ui-plugin-spec.md#8-findings-and-the-plugin-outcome-r14-r15-r21), [sounds and speaker style spec §8](ui-sounds-speaker-style-spec.md#8-the-suggested-text-speed)). |
| `ui.version` | error | A plugin `format_version` this build does not read, which is any value but 1 ([UI plugin spec §2](ui-plugin-spec.md#2-the-plugin-folder-r11-r27-g1)). |
| `ui.path.escape` | error | A path a plugin names that is not relative and confined to `ui/`: it is empty, absolute, names `..`, or is a symlink out of the folder ([UI plugin spec §7](ui-plugin-spec.md#7-confinement-and-caps-r13)). |
| `ui.cap` | error | A plugin cap exceeded: the files in `ui/`, one file's size, the folder's total, a shipped image's dimensions, a surface tree's node count or a surface tree's depth, one copy override's length, or the 128 entries of `speakers` ([UI plugin spec §7](ui-plugin-spec.md#7-confinement-and-caps-r13), [sounds and speaker style spec §9](ui-sounds-speaker-style-spec.md#9-confinement-and-caps)). |
| `ui.token.unknown` | error | A `{group.name}` reference that names no token, or a `{components.x}` value reference, which the format does not allow ([UI plugin spec §3](ui-plugin-spec.md#3-tokens-r3)). |
| `ui.token.cycle` | error | A token or component reference chain that returns to a token it is already resolving ([UI plugin spec §3](ui-plugin-spec.md#3-tokens-r3)). |
| `ui.surface.unknown` | error | A tree file for a surface format version 1 does not have ([UI plugin spec §5](ui-plugin-spec.md#5-surfaces-slots-controls-and-copy-keys-r6r9-r25)). |
| `ui.slot.unknown` | error | A tree or an item template names a slot, a control or a list the surface does not have, and a slot other than the two ornament slots that carries content nodes ([UI plugin spec §5](ui-plugin-spec.md#5-surfaces-slots-controls-and-copy-keys-r6r9-r25)). |
| `ui.slot.missing` | error | A surface's required slot, required control or required list item slot and item control is not placed exactly once ([UI plugin spec §5](ui-plugin-spec.md#5-surfaces-slots-controls-and-copy-keys-r6r9-r25)). |
| `ui.slot.duplicate` | error | A required slot, control, list or indexed-family member is placed more than once ([UI plugin spec §5](ui-plugin-spec.md#5-surfaces-slots-controls-and-copy-keys-r6r9-r25)). |
| `ui.copy.unknown` | error | A `copy` override names no key, or a `text` node names a key that belongs to another surface ([UI plugin spec §5](ui-plugin-spec.md#5-surfaces-slots-controls-and-copy-keys-r6r9-r25)). |
| `ui.copy.placeholder` | error | A `copy` override drops a placeholder its key declares, or adds one it does not ([UI plugin spec §5](ui-plugin-spec.md#5-surfaces-slots-controls-and-copy-keys-r6r9-r25)). |
| `ui.font.license` | error | A font file in `ui/` that no manifest declaration names, a declaration that names no license, and a license-text file that is missing or cannot be read ([UI plugin spec §11](ui-plugin-spec.md#11-the-renderer-and-the-reference-plugin-r16r20-r24-g6)). |
| `ui.font.unknown` | error | A typography token whose family and weight are neither one of the five embedded faces nor a face the manifest declares ([UI plugin spec §11](ui-plugin-spec.md#11-the-renderer-and-the-reference-plugin-r16r20-r24-g6)). |
| `ui.motion.forbidden` | error | A loop where [UI plugin spec §6](ui-plugin-spec.md#6-motion-r10) forbids one: on a slot, a control, a list item or a node inside a list's item template, on any node of the eight menu surfaces, on a node inside a slot that holds engine content, on a node kind other than `box`, `image` and `glyph`, or with a period under 400 ms. |
| `ui.motion.flash` | error | A loop of more than 3 flashes a second, where a flash is two opposing opacity changes of at least 0.2 between consecutive keyframes ([UI plugin spec §6](ui-plugin-spec.md#6-motion-r10)). |
| `ui.text.unstyled` | error | A text slot, control, `text` node or `glyph` whose `typography` or tone is set neither on itself nor on an enclosing `Box` ([UI plugin spec §4](ui-plugin-spec.md#4-node-kinds-r2-r4)). |
| `ui.image.format` | error | A declared image without a `.png` name, or a `.png` whose bytes are not PNG ([UI plugin spec §11](ui-plugin-spec.md#11-the-renderer-and-the-reference-plugin-r16r20-r24-g6)). |
| `ui.sound.unknown` | error | A `sounds` key that names no interface event ([sounds and speaker style spec §2](ui-sounds-speaker-style-spec.md#2-declaring-sounds-u2), [§1](ui-sounds-speaker-style-spec.md#1-interface-events-u1-u3-u4)). |
| `ui.sound.format` | error | A declared sound or blip without a `.ogg` name, or a `.ogg` whose bytes are not Ogg Vorbis ([sounds and speaker style spec §3](ui-sounds-speaker-style-spec.md#3-sound-files)). |
| `ui.speaker.invalid` | error | A `speakers` entry's `pace` outside 0.5 to 2.0, or two keys that resolve to one speaker ([sounds and speaker style spec §4](ui-sounds-speaker-style-spec.md#4-per-speaker-style-u5-u7), [§5](ui-sounds-speaker-style-spec.md#5-pace-u6)). |
| `ui.speaker.unmatched` | warning | A `speakers` key no say-line's speaker matches in any scene ([sounds and speaker style spec §4](ui-sounds-speaker-style-spec.md#4-per-speaker-style-u5-u7)). |
| `ui.speaker.no_tab` | warning | A name-tab field on the `Narrator` entry, which has no name tab ([sounds and speaker style spec §4](ui-sounds-speaker-style-spec.md#4-per-speaker-style-u5-u7)). |
| `stage.file.read` | error | A file in `stage/` that cannot be read, including a `stage/` folder with no `stage.ron` or an `image` path that is not a file in the folder ([stage plugin spec §11](stage-plugin-spec.md#11-confinement-and-caps), [§13](stage-plugin-spec.md#13-rule-ids)). |
| `stage.parse` | error | Invalid RON, a file that is not UTF-8, a field the stage format does not accept, a missing or invalid field or one of the five positions, a loop period under 400 ms, or an effect target naming no ambient or look ([stage plugin spec §1](stage-plugin-spec.md#1-the-folder-and-the-file-s1), [§2](stage-plugin-spec.md#2-positions-and-arrangement-s2), [§13](stage-plugin-spec.md#13-rule-ids)). |
| `stage.version` | error | A stage `format_version` this build does not read, which is any value but 1 ([stage plugin spec §1](stage-plugin-spec.md#1-the-folder-and-the-file-s1)). |
| `stage.path.escape` | error | A path in `stage/` that resolves outside it: it names `..`, is absolute, or is a link out of the folder or out of the pack ([stage plugin spec §11](stage-plugin-spec.md#11-confinement-and-caps)). |
| `stage.cap` | error | A §11 cap exceeded: the files in `stage/`, one file's size, the folder's total, an image over 4096 px on a side, the entries of `npcs`, `backgrounds`, `effects`, `transitions`, `ambients` or `looks`, the keyframes in one track or loop, or a track over 10 s ([stage plugin spec §11](stage-plugin-spec.md#11-confinement-and-caps)). |
| `stage.image.format` | error | A file in `stage/` that is not a PNG: another extension, or a `.png` whose bytes are not PNG ([stage plugin spec §11](stage-plugin-spec.md#11-confinement-and-caps)). |
| `stage.npc.unknown` | warning | An `npcs` key that names no NPC in the pack ([stage plugin spec §2](stage-plugin-spec.md#2-positions-and-arrangement-s2), [§13](stage-plugin-spec.md#13-rule-ids)). |
| `stage.background.unknown` | warning | A `backgrounds` key no script's `bg <id>` uses ([stage plugin spec §5](stage-plugin-spec.md#5-backgrounds-s3), [§13](stage-plugin-spec.md#13-rule-ids)). |
| `stage.position.shared` | warning | Two sprites placed at one position in a straight run (no label, jump, `if` or `choice` between them) ([stage plugin spec §2](stage-plugin-spec.md#2-positions-and-arrangement-s2), [§13](stage-plugin-spec.md#13-rule-ids)). |
| `stage.motion.rest` | error | A track that must end or start at rest does not: `appear` ends at rest and `hide` starts at rest ([stage plugin spec §7](stage-plugin-spec.md#7-tracks-appear-hide-and-move-s5), [§13](stage-plugin-spec.md#13-rule-ids)). |
| `stage.motion.flash` | error | A track with more than 3 flashes in one second ([stage plugin spec §10](stage-plugin-spec.md#10-never-blocking-skip-and-reduce-motion-s5s7), [§13](stage-plugin-spec.md#13-rule-ids)). |
| `stage.transition.unknown` | error | A `with` naming no transition in the stage plugin, or a stage `default_transition` naming no `transitions` entry ([stage plugin spec §8](stage-plugin-spec.md#8-transitions-and-fx-s4), [§13](stage-plugin-spec.md#13-rule-ids)). |
| `stage.fx.unknown` | error | A script's `fx` names no effect of the stage plugin, including a pack with no stage plugin or one that failed ([stage plugin spec §8](stage-plugin-spec.md#8-transitions-and-fx-s4), [§13](stage-plugin-spec.md#13-rule-ids)). |
| `stage.fx.target` | error, or warning off stage | A missing or extra NPC argument for the effect's kind (a `stage` effect takes none and a `sprite` effect one), or a `sprite` effect on an NPC not on stage within a straight run of lines (no label, jump, `if`, `else` or `choice` between them) ([stage plugin spec §8](stage-plugin-spec.md#8-transitions-and-fx-s4), [§13](stage-plugin-spec.md#13-rule-ids)). |
| `lang.file.read` | error | Unreadable `lang/` or `lang/<tag>/` file, non-directory directly in `lang/`, or `lang/<tag>/` missing `lang.ron` ([language-pack spec §9](language-pack-spec.md#9-rule-ids-c3)). |
| `lang.parse` | error | Invalid RON, non-UTF-8 bytes, unknown field, blank `name` or `pack_name`, stray file outside `lang.ron` and `scenes/*.ron`, duplicate resolved speaker key or `Narrator` in `speakers` ([language-pack spec §9](language-pack-spec.md#9-rule-ids-c3)). |
| `lang.version` | error | A `format_version` other than `1` ([language-pack spec §9](language-pack-spec.md#9-rule-ids-c3)). |
| `lang.path.escape` | error | A path or symlink leaving `lang/` or `lang/<tag>/` ([language-pack spec §8](language-pack-spec.md#8-confinement-and-caps-f1), [§9](language-pack-spec.md#9-rule-ids-c3)). |
| `lang.cap` | error | A language-pack cap exceeded ([language-pack spec §8](language-pack-spec.md#8-confinement-and-caps-f1), [§9](language-pack-spec.md#9-rule-ids-c3)). |
| `lang.tag.invalid` | error | A `lang/<tag>/` folder name outside the restricted BCP 47 grammar ([language-pack spec §1](language-pack-spec.md#1-source-language-tags-and-the-folder-f1-f2-f3-l3-l6), [§9](language-pack-spec.md#9-rule-ids-c3)). |
| `lang.tag.duplicate-source` | error | A `lang/<tag>/` folder whose tag equals `pack.ron`'s source `language` ([language-pack spec §9](language-pack-spec.md#9-rule-ids-c3)). |
| `lang.copy.unknown` | error | A `copy` override key not in `copy::KEYS` ([language-pack spec §2](language-pack-spec.md#2-content-keys-speakers-values-and-placeholders-l1-l5-l7-l11), [§9](language-pack-spec.md#9-rule-ids-c3)). |
| `lang.placeholder` | error | A translated say-line or `copy` override with missing, extra or malformed `{var}` placeholders ([language-pack spec §2](language-pack-spec.md#2-content-keys-speakers-values-and-placeholders-l1-l5-l7-l11), [§9](language-pack-spec.md#9-rule-ids-c3)). |
| `lang.partial` | warning | One summary warning per valid partial language, reporting translated/total counts and percentage ([language-pack spec §4](language-pack-spec.md#4-completeness-partial-display-and-stale-entries-l5-l6), [§9](language-pack-spec.md#9-rule-ids-c3)). |
| `lang.stale` | warning | One warning per stale scene file, say-line, choice, speaker, tagline or state-value key ([language-pack spec §4](language-pack-spec.md#4-completeness-partial-display-and-stale-entries-l5-l6), [§9](language-pack-spec.md#9-rule-ids-c3)). |

The `author.*` ids are the authoring profile's, and each profile ticket adds its family's ids here as it builds them ([authoring profile spec §8](authoring-profile-spec.md#8-rule-ids)). *(Amended 2026-12-13: every id in the group is built — the folder's, the voices' and the five lint kinds' — so this table is the set `--check` and the draft gate report ([authoring profile spec §10](authoring-profile-spec.md#10-amendments)).)*

The `ui.*` ids are the UI plugin's, and each plugin ticket adds its family's ids here as it builds them ([UI plugin spec §8](ui-plugin-spec.md#8-findings-and-the-plugin-outcome-r14-r15-r21)). *(Amended 2026-12-17: every `ui.sound.*` and `ui.speaker.*` id is built and this table is the set `--check` reports, with the `ui.cap` and `ui.parse` additions above; [sounds and speaker style spec §11](ui-sounds-speaker-style-spec.md#11-rule-ids).)*

The `stage.*` ids are the stage plugin's, and every id in the family is built ([stage plugin spec §13](stage-plugin-spec.md#13-rule-ids)). `stage.file.read`, `stage.parse`, `stage.version`, `stage.path.escape`, `stage.cap` and `stage.image.format` are the folder's and format's rules; `stage.motion.rest` and `stage.motion.flash` are the tracks', transitions', effects' and loops' rules; `stage.npc.unknown` and `stage.background.unknown` are the `npcs` and `backgrounds` maps' warnings; `stage.position.shared` is the placements' warning; `stage.transition.unknown` is the `with` name's and `default_transition`'s rule; and `stage.fx.unknown` and `stage.fx.target` are the `fx` rules, judged against the loaded stage plugin and, for an unknown name, even with none. *(Amended 2026-12-19, with the stage plugin build: every `stage.*` id is built and this table is the set `--check` reports.)*

The `lang.*` ids are the language-pack plugin's, and every id in the family is built ([language-pack spec §9](language-pack-spec.md#9-rule-ids-c3)). *(Amended 2026-12-19, with the language-pack engine build: every `lang.*` id is built and this table adds them.)*

A `.keiko` case reports Keiko's own ids ([Keiko spec §10.2](keiko-spec.md#102-rule-ids)) as errors (§7).

## 5. Assets (C2, second bullet)

*Decided 2026-11-19: split like [UI R21](ui-plugins.md#7-developing-and-checking-a-plugin): the engine lists and checks existence, the player decodes. Normal boot keeps today's silent degradation.*

- **The engine lists every reference.** A new read-only accessor on a loaded pack yields every asset the pack's files reference, with the file and line of each reference: each `bg <id>` and the manifest's `title_backdrop` (`assets/backgrounds/<id>.png`), each `sprite <npc> <pose>` (`assets/sprites/<npc>/<pose>.png`) and each `play <id>` (`assets/audio/<id>.ogg`). It covers every line of every scene, including branches and arms no playthrough takes ([content format §3](content-format.md#3-dialogue-dsl-unmei)). `stop <id>` names a sound `play` already names, so it adds no reference.
- **Missing files are an engine rule.** The check reports one `pack.asset.missing` finding per distinct missing path, at its first reference in finding order (§3), and the message counts every reference. It needs no new engine dependency. *(Amended 2026-11-20: the message reports the total, as rule 10 states.)*
- **Decoding is a player rule.** For each path that exists, the check loads the file through the player's own asset loaders, the same image and audio loaders play uses ([`app/src/presentation/assets.rs`](../app/src/presentation/assets.rs)), in a headless app with no window and no audio device. A load that fails is one `pack.asset.decode` finding at the path's first reference. What passes the check therefore decodes in play.
- **Unreferenced files are ignored.** A file in `assets/` that no pack file names is not checked, matching the gallery's rule that declared references are the only ones ([content format §2](content-format.md#2-pack-layout)). The optional `sfx_select` sound is not referenced by any pack file, so it is not checked.
- **Boot does not change.** Play still loads assets lazily, and a missing or broken file stays the silent degradation of the [failure inventory](runtime-hardening.md#runtime-failure-posture) rows 3–5. Only `--check` runs §5.

## 6. Flow lint (C2, fourth bullet)

The check builds a control-flow graph over the loaded pack and reports three warnings. The graph is **state-blind**: both arms of every `if` are reachable, every option of every `choice` is reachable, and every landing key of every `decide` is reachable, whatever the state and the decision would be.

- **Nodes and edges.** A node is a line position. Each line flows to the next line, except a `jump`, which flows only to its target, and a `choice` or `decide`, which flows to each of its targets. A target resolves exactly as at runtime: a local label first, then a scene file's first line ([content format §5](content-format.md#5-transitions)).
- **`flow.unreachable-scene`.** A scene no path from the manifest's entry scene reaches. One finding per scene, on the scene file with an empty path. The Timeline does not count as a path, because it only restarts scenes the player has already reached ([Timeline](title-and-menu.md#timeline)).
- **`flow.unreachable-label`.** A label in a reachable scene that no path reaches. One finding per label, at its line. A label inside an unreachable scene is not reported again.
- **`flow.no-exit`.** A reachable scene from whose first line no path reaches the end of the file or a jump to another scene, so play can never leave it. One finding per scene, with an empty path.
- **Already an error.** C2 also lists "a `decide` with no label for one of its landing keys". The loader already rejects that as a `pack.decision` error ([content format §4](content-format.md#4-decision-configs-and-decision-points)), and existing behavior is kept, so flow lint adds no rule for it.

Keiko's exploration lists unreached labels as coverage ([Keiko spec §9.3](keiko-spec.md#93-coverage-k25)). Its view is dynamic and limited by a budget. Flow lint is static and complete. Each reports independently.

## 7. Keiko cases

As the [Keiko spec §11](keiko-spec.md#11-check-and-packaging) already settled, the check runs the engine's Keiko validation over every case under `tests/`, `tests/findings/` included, in byte order of their relative paths. Each case finding is an error. The check runs no take.

When the pack fails to load, the check runs only the case parser: the version line, the syntax and the header order. The reference checks need the loaded pack's facts, so they run only when the pack loads. *(Amended 2026-11-19.)*

## 8. Output and exit codes (C3)

- **Text** is the default: one line per finding, `<severity>: <display> [<rule>]`, using §2's display form, then a summary line, `check: <e> errors, <w> warnings`.
- **JSON.** `--format json` prints one document to stdout: `{ "findings": [{ "file", "path", "rule", "severity", "message" }], "errors": <e>, "warnings": <w> }`, findings in §3's order.
- **When the pack fails to load.** If `load_pack` fails, the check reports its findings and the case-parser findings of §7. It runs no asset rule (§5) and no flow lint (§6), because each needs the loaded pack, which a failed load does not return. *(Amended 2026-11-19: this bullet first said the existence rule and every case rule still run. Neither can: `load_pack` returns no partial pack, and Keiko's reference checks need the loaded one.)* *(Amended 2026-11-20: `load_pack`'s warnings are not reported either. A failed load's warnings describe files a broken pack happens to agree on, and the error screen has never shown them, so the check keeps them out and reports only the errors.)*
- **Exit codes.**

  | Code | Meaning |
  |---|---|
  | 0 | No error finding. Warnings may be present. |
  | 1 | At least one error finding. For the preview, also a render failure (§9.4). |
  | 2 | Usage error. |

## 9. The preview (C4, C5, C7) — slice 2

The preview is a generated Keiko case run through Keiko's take engine, the one replay the [Keiko spec §12](keiko-spec.md#12-the-shared-replay-k29) defines. [`app/src/keiko/preview.rs`](../app/src/keiko/preview.rs) already builds that case from `--scene`, `--at`, `--state` and `--pick`. Each frame is drawn by the render path of [Keiko spec §13](keiko-spec.md#13-slice-2-frames-and-position-clicks-k14-k9): the player's own composition at 1280×720 on wgpu's fallback adapter, with no window and no GPU (C7).

### 9.1 What it renders

- **`--at SCENE:LINE`** writes one frame, `DIR/at-<scene>-<line>.png`, at the park that line produces. The line must be a say-line, a `choice` or a `decide`. Any other line is a `keiko.case.reference` finding, and so is a line the default picks cannot reach.
- **`--scene ID`** writes a frame at every park the replay meets from the scene's first line until it leaves the scene, `DIR/scene-<id>-<line>.png`, taking the default picks and fallbacks (C5).
- **`--preview DIR` alone** writes the fixture states of §9.2.
- **`--state FILE`** and **`--pick N,N,...`** override the initial state and the picks, in the formats the Keiko spec §12 defines. They apply to every mode above. *(Amended 2026-11-20: a `--state` file that cannot be read or decoded is a `keiko.case.reference` finding naming the file, because it is the request's own argument rather than part of the pack.)* *(Amended 2026-11-29: a `--pick` outside `1..=min(9, options)` at the choice it reaches is a `keiko.case.reference` finding that names the pick and the choice's option count, and writes no frame. The replay no longer clamps it, and a `pick` step takes 1 to 9.)* *(Amended 2026-12-19: `--lang TAG` renders every mode above in that language pack, defaulting to the pack's source language. A tag that is invalid, absent or failed validation is one `keiko.case.reference` finding naming the tag, and no frame is written.)*

A rerun overwrites the files it names and leaves every other file in `DIR` alone.

*(Amended 2026-11-20.)* A scene id, whether `--scene`'s or the one in `--at SCENE:LINE`, is written as one bare token in the generated case, so an id containing whitespace is a usage error: exit 2, no frame. A `--scene` walk stops after 10,000 parks and reports `keiko.defensive`, because a scene that never ends is an authoring defect and a preview cannot render that many frames.

### 9.2 Fixture states (C4)

*Decided 2026-11-19: the preview renders today's surfaces now. The UI plugin spec replaces this table with variant E's surfaces.* *(Amended 2026-12-12, with the UI plugin build's close-out: the table below is the replacement, and [`app/src/states/mod.rs`](../app/src/states/mod.rs) owns it — one entry per state, in this order, with the steps that reach it ([UI plugin spec §14](ui-plugin-spec.md#14-amendments)). The play and overlay states follow the pack's own walk along `--pick` and carry the request's `--state` overrides; the two title states raise fixed commands. The replaced table's `menu-<section>` row is now `contents-<section>`, and its nine `confirm-<kind>` kinds keep their names.)*

Each state is reached by Keiko steps over the pack under preview, from a fresh take, and written as `DIR/<state>.png`:

| State | Reached by |
|---|---|
| `title-fresh` | Boot with nothing to continue, so `Continue` is disabled. |
| `title-continue` | Play to the first say-line, `Esc`, `Tab`×6, `Enter`, `Exit to title`, then `Yes`, so `Continue` is enabled. |
| `title-settings` | The title's own Settings door, by activating `title.settings`. |
| `say` | The first say-line a speaker other than `Narrator` says, fully revealed. |
| `narration` | The first say-line spoken by `Narrator`, fully revealed. |
| `choice` | The first `choice` park, its options on screen. |
| `decision` | The first `decide` park, held pending with `decision-hold`. |
| `scene-end` | The play surface after the script's last line, with no parked line. |
| `contents-save` | The contents page at the first say-line, opened with `Esc`: the Save section, its first ledger row focused. |
| `contents-load` | The contents page, `Tab`×2 then `Enter`: the Load section. |
| `contents-timeline` | The contents page, `Tab`×4 then `Enter`: the Timeline section. |
| `contents-gallery` | The contents page, `Tab`×5 then `Enter`: the Gallery section. |
| `contents-settings` | The contents page, `Tab`×6 then `Enter`: the Settings section. |
| `still` | The gallery's first card activated, so the still view is open. |
| `legacy-picker` | The contents page's Save section, `overlay.legacy`: the one-time import dialog, which only a pack carrying an importable legacy save beside it offers. |
| `confirm-overwrite` | `Save` on slot 1, twice. |
| `confirm-load` | `Save` on slot 1, then `Load` on slot 1. |
| `confirm-reset-audio` | The Settings section's `settings.reset-audio`. |
| `confirm-reset-play` | The Settings section's `settings.reset-play`. |
| `confirm-new-game` | The title's `New Game` row, reached through `Exit to title`. |
| `confirm-quit` | The title's `Quit` row, reached through `Exit to title`. |
| `confirm-exit-to-title` | The Settings section's `overlay.exit-to-title`. |
| `confirm-clear-key` | The Settings section's `settings.clear-key`. |
| `confirm-timeline-jump` | The Timeline's card for the entry scene, the one card a fresh take has read, so the pack must declare a scene order. |

A state the pack cannot reach, such as `narration` in a pack with no narrator, or a confirm whose precondition a take cannot set up, writes no file. It is reported as a `preview.state.unreachable` warning naming the state. The preview exits 0 when only such warnings occur.

*(Amended 2026-12-19, with the language-pack slice 3 build: the contents page's section walk now includes Backlog after Load, so the Timeline, Gallery and Settings Tab counts include that section, per [language pack spec §13](language-pack-spec.md#13-amendments) and [title-and-menu § Backlog](title-and-menu.md#backlog).)*

*(Amended 2026-12-19, with the stage plugin build.)* A pack with a loaded stage plugin adds two frame kinds beyond the fixture states above: `stage-positions.png` shows one sprite at each of the five positions with the play frame, and one `stage-bg-<id>.png` per `backgrounds` entry shows that background with its fit, treatment, vignette and ambient overlays at their first keyframe, with toggled ambients and the active look cleared ([stage plugin spec §12](stage-plugin-spec.md#12-the-preview)). The names follow the speaker frames' rule. A pack with no loaded stage plugin writes neither kind.

### 9.3 The pack must load

The preview first runs `load_pack`. If the pack fails to load, the preview prints those findings in §8's format, writes no frame and exits 1. It does not run the rest of the check.

### 9.4 No renderer

A machine with no fallback adapter fails the preview with `keiko.render.unavailable` and exit 1, before any frame. The check (§1–§8) needs no renderer.

### 9.5 Motion (C6)

*(Amended 2026-12-19, with the stage plugin build.)* No pack produces motion without a stage plugin, and the stage plugin now produces it. The [stage plugin spec §12](stage-plugin-spec.md#12-the-preview) settles the stage's preview frames as still images (`stage-positions.png` and `stage-bg-<id>.png`), because a still frame already shows what Reduce motion shows; C6's start, middle and end keyframe strips remain unbuilt, and the preview takes no Reduce motion flag.

## 10. One code path (UI R24)

- The check and the boot call the same `load_pack`, so a pack that passes the check's load rules loads in play.
- The check's extra rules (§5, §6, §7) run after the load and never change what the boot accepts.
- The preview draws through the player's own composition. Its frames may differ slightly from GPU frames. The native Monitor walk stays the rendered gate (C7).

## 11. The gate and the docs

**Slice 1**

- **Fixture packs.** `app/tests/check/<name>/` holds small packs that each break one family of rules: a broken `pack.ron` beside a broken scene (§3), a missing and an undecodable asset, an unreachable scene, an unreachable label and a scene with no exit (§6), and an invalid case (§7).
- **The gate.** `app/tests/check_gate.rs` runs the built `unmei-play` (`CARGO_BIN_EXE_unmei-play`) with `--check --format json` over the demo pack, which must exit 0 with no finding, and over each fixture pack, which must exit with the expected code and findings. The `check` workflow's existing test step runs it.
- **Docs.** The demo pack's `AGENT-GUIDE.md` gains a check section. The Guide's [Write your first pack](guide/write-your-first-pack.md) gains a step that runs `--check`. [`GLOSSARY.md`](../GLOSSARY.md) widens **Finding** to any problem the loader, the check, the preview or Keiko reports, with a severity, and adds **Check** and **Flow lint**. [`testing.md`](testing.md) names the check gate.

**Slice 2**

- **The gate.** `app/tests/preview_gate.rs` runs `--preview` over the demo pack on the software rasterizer, as Keiko's slice-2 tests do, and asserts that every §9.2 state the demo pack can reach is written as a 1280×720 PNG.
- **Docs.** The demo pack's `AGENT-GUIDE.md` gains a preview section. The Guide's [Test your pack](guide/test-your-pack.md) gains the preview.

## 12. Amendments

Each of these is amended in place on 2026-11-19, with a dated pointer to the section here:

- [Plugin family C2](plugin-family.md#5-pack-wide-check-and-preview): a `decide` with no label for a landing key stays a load error (§6), and C6 is deferred to the stage plugin spec (§9.5).
- [Plugin readiness §4](plugin-readiness.md#4-suggested-spec-order): step 1 builds G2. G1 moves to the first plugin-kind spec.
- [Pack layout](content-format.md#2-pack-layout): assets are still not checked at load, but `--check` checks them (§5).
- [Crate boundaries](architecture.md#crate-boundaries-and-invariants): the engine's `finding` module and asset reference list, and `unmei-play`'s `--check` and `--preview` modes.

*(Amended 2026-12-19, with the stage plugin build: §4's rule table and §9's preview frames and motion now cover the built stage plugin, through [stage plugin spec §15](stage-plugin-spec.md#15-amendments).)*

*(Amended 2026-12-19, with the language-pack slice 3 build: §1's preview command gains `--lang TAG`, §9.1 defines what it renders and how invalid, absent and failed tags fail, §9.2's contents Tab counts include the Backlog section, and §13 adds rules 29 and 30, through [language pack spec §13](language-pack-spec.md#13-amendments).)*

## 13. Validation rules (the build's test list)

**Slice 1**

1. The grammar accepts each §1 form, and rejects with exit 2: `--check` with a Keiko mode, `--check` with `--preview`, `--dev` with either, `--scene` or `--at` without `--preview`, `--scene` with `--at`, and a preview `DIR` inside the pack.
2. `--check` creates no window and never writes or reads the pack's sidecars or the user's credential file. A test points `APPDATA`/`XDG_CONFIG_HOME` at a canary folder and asserts it is untouched.
3. A pack with an invalid `pack.ron` and a scene with a syntax error reports both, and skips the manifest rules without inventing findings for them.
4. A pack with an invalid `state.ron` still reports a `jump` to a missing target in a scene.
5. Two syntax errors in one scene file report only the first.
6. Every error and warning site in the loader and the parser carries an id from §4. A test loads one fixture per id and asserts the id.
7. The display form of every loader error the error screen showed before the change is byte-identical after it, across the existing loader and parser test messages.
8. The author CLI's staged validation and its corrections text are unchanged: the existing CLI tests pass without edits to their expected messages.
9. The asset reference list holds every `bg`, `sprite`, `play` and `title_backdrop` reference, including those inside `if` arms and after a `choice`.
10. A missing sprite referenced three times reports one `pack.asset.missing` at its first reference, and the message says three.
11. A truncated PNG and a text file named `.ogg` each report `pack.asset.decode`. A valid asset reports nothing.
12. A file in `assets/` that nothing references reports nothing.
13. A scene reachable only through a decision landing is reachable. A scene nothing jumps to reports `flow.unreachable-scene`.
14. A label behind a `jump` that skips it reports `flow.unreachable-label`. A label reached by falling through does not.
15. A scene whose every path loops back through a choice reports `flow.no-exit`. A scene with one option that leaves does not.
16. An invalid case under `tests/` reports its Keiko finding as an error, and the check exits 1.
17. Findings come out in §3's order, and the same pack gives byte-identical JSON twice.
18. A pack with only warnings exits 0. A pack with an error exits 1.
19. The demo pack passes `--check` with no finding.
20. The boot's error screen lists every load error `--check` reports for a pack that fails to load. *(Amended 2026-11-20: `--check` also reports the case-parser findings of §7 there, and the boot reads no case.)*

**Slice 2**

21. `--at reunion:<line of a say-line>` writes one 1280×720 PNG at `DIR/at-reunion-<line>.png`. A line that is not a park reports `keiko.case.reference` and writes nothing.
22. `--scene first_meeting` writes one PNG per park the default picks meet in that scene.
23. `--pick 2` reaches the second option's branch. In `epilogue`, `--state` setting `affinity_level` to `"high"` reaches the say-line in the `if` arm that the initial state skips.
24. `--preview DIR` alone over the demo pack writes every §9.2 state the demo pack can reach, and reports each other state as `preview.state.unreachable`.
25. A pack that fails to load writes no frame and exits 1 with its findings.
26. With no fallback adapter, the preview fails with `keiko.render.unavailable` and exit 1.
27. A rerun overwrites the same files and leaves an unrelated file in `DIR` untouched.

**Slice 1, added 2026-11-19** *(numbered after slice 2 so that earlier rule numbers stay stable)*

28. A pack that fails to load, with a missing asset, an unreachable scene, one case with a bad version line and one case that names an unknown scene, reports the load findings and the `keiko.case.version` finding only: no `keiko.case.reference`, asset or flow finding.

**Language packs (slice 3), added 2026-12-19** *(numbered after the earlier rules so existing numbers stay stable)*

29. `--check` lays out the source language and every valid `lang/<tag>/` through the same layout rules, so expanded or CJK translated text that overflows fails the check.
30. `--preview --lang TAG` renders in the requested language through the embedded Noto fallback faces, defaults to the source language, and exits 1 with one `keiko.case.reference` finding when the tag is invalid, absent or failed validation.

## 14. Out of scope

- G1, the plugin-folder loader, and every plugin kind's rules and surfaces. Each kind's spec adds them.
- Motion keyframe strips (C6); the stage plugin spec previews still frames instead.
- Recovery inside the scene parser after a syntax error.
- Decoding assets at boot, or any change to play's asset degradation.
- A check command in the author CLI.
- Comparing preview frames with stored frames.
- The preview's language flag was added by the language-pack spec ([§10](language-pack-spec.md#10---check---preview-and-keiko-c1c5)); the stage plugin spec settles that the preview takes no Reduce motion flag ([§12](stage-plugin-spec.md#12-the-preview)).
