---
title: Stage plugin — build-ready spec
summary: The build-ready spec for the stage plugin, covering named positions, background looks, speaker focus, stage motion, `fx`, Reduce motion and the check.
keywords:
  - presentation-surface
  - dialogue-dsl
  - pack-validation
  - save-slots
  - settings-file
  - content-pack
  - text-skip
---
# Stage plugin — build-ready spec

**Status (2026-12-19).** **Built.** The stage format and its static rules, the stage shader, positions and mirroring, focus, backgrounds, looks, tracks, transitions, `fx` effects, ambient and idle loops, Reduce motion, save version 3 and the preview's stage frames are built on the integration branch `spec/340-stage-plugin`, which opens one pull request to `main`. This page turns the accepted [plugin family requirements](plugin-family.md#3-stage-plugin) S1–S8 into a build-ready spec. The decisions marked *decided 2026-12-17* come from the maintainer's requirements review on [issue #13](https://github.com/SairaDev02/unmei-vn/issues/13).

**What this spec covers.** A new plugin kind, the **stage plugin**: one `stage/stage.ron` file and its images, read by the player. With no `stage/` folder, the **reference stage** draws today's stage exactly, so every existing pack looks as before.

**Three build slices** (*decided 2026-12-17*). Each slice ships on its own.

1. **Placement** (§1–§4): the format, the reference stage, `at <position>`, mirroring, `hide all` and save version 3.
2. **Look** (§5–§6): background fit, treatment, pre-blurred images, looks, speaker focus and the stage shader.
3. **Motion** (§7–§10): appear, hide and move tracks, background transitions, `fx`, ambient and idle loops, skip, Reduce motion and the flash cap.

Done when §16's rules pass.

---

## 1. The folder and the file (S1)

- **One file.** `stage/stage.ron` holds the format version and every rule below. Its PNG images sit beside it in `stage/`.
- **Format version 1**, matched exactly, with additive changes keeping the version (plugin family F1).
- **Coordinates.** Every position, offset and size is in pixels in the 1280×720 stage, with the origin at the centre and y pointing up, as the stage is drawn today.
- **Kinds fail alone** (F3). A stage plugin with any error is not used: the reference stage draws instead, the UI plugin is unaffected, and the reason is logged. `--check` reports every error.

## 2. Positions and arrangement (S2)

*Decided 2026-12-17.*

- **Five positions**, a fixed list: `far_left`, `left`, `center`, `right` and `far_right`. A stage plugin must place all five. A missing one is `stage.parse`.
- **A position** has an `x` centre, a `y` baseline, a `scale`, a `layer` and an optional `flip`. A higher layer draws in front. Equal layers draw in NPC-id order.
- **`sprite <npc_id> <pose> at <position>`** places the sprite. An unknown position is `pack.scene.syntax`.
- **A sprite keeps its position.** A later `sprite` line without `at` changes the pose only. A placed sprite leaves its position only through another `at`, a `hide` or `hide all`.
- **Unplaced sprites** use the plugin's `auto` arrangement: `spacing`, `y`, `scale` and `layer`. They are arranged among themselves, centred on x = 0 in NPC-id order, and ignore placed sprites.
- **A shared position.** Two sprites at one position are both drawn, layered by NPC id. `--check` warns, `stage.position.shared`, only when both placements happen within one straight run of lines (no label, jump, `if` or `choice` between them).
- **Per-NPC entries** in `npcs`, keyed by NPC id, may give an `offset` (x, y) added at every position, `flip: false` to opt out of mirroring, and an `idle` loop (§9). A key that names no NPC is `stage.npc.unknown`, a warning.
- **Mirroring** (*decided 2026-12-17*). A position with `flip: true` mirrors every sprite placed there, except an NPC that opts out. Unplaced sprites never flip.

**The reference stage** places the five positions at x = −480, −240, 0, 240 and 480, all at y = −120, scale 1, layer 0, with no flip. Its `auto` arrangement is spacing 240, y −120, scale 1, layer 0, which is today's layout.

## 3. `hide all`

*Decided 2026-12-17.*

- `hide all` hides every sprite on stage, playing each one's hide track (§7) together. The background, the ambient overlays and the look stay.
- `all` becomes a reserved NPC id. An NPC file `npcs/all.ron` is `pack.npc`. No reserved-id check exists today, so this is a small breaking change for a pack with an NPC named `all`. No fixture or example pack has one.

## 4. Saves (ADR 0006)

*Decided 2026-12-17.*

- `StagingState` gains three fields, each with `#[serde(default)]`:
  - each sprite's optional position;
  - the active ambient set, as names (§9);
  - the active look, as an optional name (§6).
- `SAVE_VERSION` rises to 3. Version 1 and 2 saves load with every sprite unplaced, no ambient toggled and no look. An older player refuses a version 3 save, as ADR 0006's floor rule requires.
- **Loading shows end states.** No track replays on load. Background-tied ambients start with their background.
- A save naming a position, ambient or look the current plugin lacks loads with that field dropped and one log line, because the plugin can change between sessions.

## 5. Backgrounds (S3)

*Decided 2026-12-17.*

A `backgrounds` entry, keyed by background id, may set:

| Field | Meaning |
|---|---|
| `fit` | `cover`, `contain` or `stretch`. The default is `stretch`, today's behaviour. `contain` letterboxes on the stage's clear colour. |
| `image` | A PNG inside `stage/` drawn instead of `assets/backgrounds/<id>.png`. This is how blur works: the author ships a pre-blurred copy. The gallery keeps showing the pack's own background. |
| `tint`, `brightness`, `saturation` | Through the stage shader (§6). |
| `vignette` | A strength from 0 to 1. The player generates the gradient once. |
| `ambient` | Names of ambient loops (§9) that run while this background shows. |

A key naming no background the scripts use is `stage.background.unknown`, a warning.

## 6. Looks, focus and the stage shader (S3)

*Decided 2026-12-17.*

- **The stage shader.** One shared material draws every stage image (background, sprites and overlays) with a `tint` colour, a `brightness` and a `saturation`. It is the player's first custom shader, and it lives in the player alone. With neutral values it draws exactly as a plain sprite.
- **Looks.** A `looks` entry is a named stage-wide `tint`, `brightness`, `saturation` and `vignette`, applied on top of the background's own. One look is active at a time; switching one on replaces the active one. An `fx` switches a look on or off (§8).
- **A look lasts until switched off.** It stays through background changes and scene jumps, and the save stores it (§4).
- **Speaker focus.** An optional `focus` gives the `brightness` and `saturation` for sprites that are not speaking. It applies only while a say-line whose speaker matches a sprite is shown (S8). Narration, an unmatched speaker, a choice and every menu show all sprites unfocused. The reference stage has no focus.
- **The match** reuses the engine's speaker match (`engine/src/content/speaker.rs`) on the source speaker text.

## 7. Tracks: appear, hide and move (S5)

*Decided 2026-12-17.*

- **A track** is a one-shot run of keyframes with a `duration_ms` and an easing. It reuses the [UI plugin's keyframe](ui-plugin-spec.md#6-motion-r10): `opacity`, `x`, `y`, `scale` and `rotation_deg`, evenly spaced, with omitted properties neutral, and its `linear` or `ease-in-out` easing.
- **Sprite tracks.** A plugin may define `appear`, `hide` and `move`:
  - `appear` must end at rest (every property neutral). It plays when a sprite first enters the stage.
  - `hide` must start at rest. The sprite is removed at its end.
  - `move` gives a duration and an easing. A placed sprite slides to its new position over it.
- **A pose change swaps instantly**, as today.
- The reference stage defines no tracks, so everything stays instant.

## 8. Transitions and `fx` (S4)

*Decided 2026-12-17.*

- **Background transitions.** A `transitions` entry is a named pair of tracks, `from` for the old background and `to` for the new. Behind both is the stage's clear colour, so a fade through black is two opacity tracks.
  - The plugin may name a `default_transition`.
  - `bg <id>` uses the default, and `bg <id> with <name>` picks one. An unknown name is `stage.transition.unknown`.
  - The reference stage cuts, as today.
- **`fx`.** An `effects` entry is one of four kinds:

  | Kind | Script form | What it does |
  |---|---|---|
  | `stage` | `fx <name>` | A track on the whole stage, or on a full-stage colour layer for a flash. |
  | `sprite` | `fx <name> <npc_id>` | A track on one sprite. |
  | `ambient_on` / `ambient_off` | `fx <name>` | Starts or stops a named ambient loop (§9). |
  | `look_on` / `look_off` | `fx <name>` | Switches a named look on, or switches the active look off. |

- **Every track effect ends at rest.** A `stage` or `sprite` track whose last keyframe is not neutral is `stage.motion.rest`. Only ambient and look toggles leave state.
- **Script checks:**
  - an unknown name is `stage.fx.unknown`, including when the pack has no stage plugin;
  - a missing or extra NPC argument is `stage.fx.target`;
  - a sprite effect on an NPC not on stage within a straight run of lines is `stage.fx.target`, a warning.
- **Under the reference stage**, or a stage plugin that failed (F3), `fx` does nothing visible.
- **Effects move only the stage.** The text box and every menu stay still.

## 9. Ambient and idle loops (S3, S5)

*Decided 2026-12-17.*

- **Ambient loops.** An `ambients` entry names a PNG inside `stage/` and a UI-plugin loop (keyframes, a period of at least 400 ms and an easing). It draws above the sprites and below the text box.
  - It runs while a background that lists it shows, or after an `ambient_on` effect until an `ambient_off`.
  - Toggled ambients are saved (§4).
- **Idle loops.** An NPC's `idle` names a loop that runs on its sprite while it is on stage. Frame-swapping blinks are out of scope.
- **Real time.** Both run on real time, as UI loops do, so they keep running under the presentation pause.

## 10. Never blocking, skip and Reduce motion (S5–S7)

- **Never blocking** (S5). No track or loop gates input or delays auto, whose timing does not change. A key press finishes every running track at once and advances as today.
- **Skip** (S6). While text skip runs, every track cuts to its end. Ambient and idle loops keep running.
- **Reduce motion** (S7; *decided 2026-12-17*):
  - It is stored as `play.reduce_motion`, off by default.
  - It is drawn as a required `settings.reduce-motion` row in every UI plugin's Settings trees, the reference plugin's and Gothic's included. A plugin whose Settings tree lacks it is `ui.slot.missing`.
  - When on, every stage track cuts to its end, and ambient, idle and UI loops are held at their first keyframe. This holds the UI plugin's loops still too, which amends UI R10.
- **The flash cap** (S7). Every track and loop is checked with the [UI plugin's flash definition](ui-plugin-spec.md#6-motion-r10). More than 3 flashes in any one second is `stage.motion.flash`. A track shorter than a second counts its whole length.

## 11. Confinement and caps

Confinement is the UI plugin's, applied to `stage/`: a path outside it is `stage.path.escape`, and an unreadable file is `stage.file.read`. Every image is PNG; another format is `stage.image.format`. Each cap is `stage.cap`:

| Cap | Limit |
|---|---|
| Files in `stage/` | 256 |
| One file | 16 MiB |
| All files | 64 MiB |
| Image size | 4096 × 4096 |
| `npcs`, `backgrounds` entries | 128 each |
| `effects`, `transitions`, `ambients`, `looks` entries | 64 each |
| Keyframes in one track or loop | 64 |
| One track's duration | 10 s |

## 12. The preview

*Decided 2026-12-17.*

`--preview` writes two kinds of frame for a pack with a stage plugin:

- `stage-positions.png`: one sprite at each of the five positions, with today's play frame.
- `stage-bg-<id>.png`, one per `backgrounds` entry: that background with its fit, treatment and ambient overlays at their first keyframe.

The file-name rule is the speaker frames' ([UI sounds spec §10](ui-sounds-speaker-style-spec.md#10-the-check-and-the-preview)). A still frame already shows what Reduce motion shows, so the preview takes no Reduce motion flag.

## 13. Rule ids

Each joins the [check's rule-id table](check-preview-spec.md#4-rule-ids-c3). Errors fail the stage plugin; warnings never fail the pack.

| Rule | Severity | Meaning |
|---|---|---|
| `stage.file.read` | error | A file in `stage/` cannot be read. |
| `stage.parse` | error | `stage.ron` does not parse, or a position is missing. |
| `stage.version` | error | An unsupported format version. |
| `stage.path.escape` | error | A path resolves outside `stage/`. |
| `stage.cap` | error | A §11 cap is exceeded. |
| `stage.image.format` | error | An image that is not PNG. |
| `stage.motion.rest` | error | A track that must end or start at rest does not. |
| `stage.motion.flash` | error | More than 3 flashes in one second. |
| `stage.fx.unknown` | error | A script's `fx` names no effect. |
| `stage.fx.target` | error, or warning off stage | A wrong NPC argument, or an NPC not on stage. |
| `stage.transition.unknown` | error | A `with` names no transition. |
| `stage.npc.unknown` | warning | An `npcs` key that names no NPC. |
| `stage.background.unknown` | warning | A `backgrounds` key no script uses. |
| `stage.position.shared` | warning | Two sprites placed at one position in a straight run. |

`pack.npc` gains the reserved id `all`, and `pack.scene.syntax` covers an unknown position.

## 14. Fixtures, Keiko, the showcase and the docs

- **Fixture packs** beside the check fixtures, one per new rule id.
- **Keiko** (*decided 2026-12-17*). `expect sprite <npc> <pose> at <position>` checks the placed position; without `at` it behaves as today. `settings.reduce-motion` joins the control ids.
- **The showcase** (*decided 2026-12-17*). The Gothic mood fixture gains a `stage/`: all five positions with mirroring, focus, a pre-blurred background, a rain ambient, a sepia look, a crossfade transition, an idle loop, and one `stage` and one `sprite` effect.
- **What may change** in the reference plugin and the demo pack, said outright this time:
  - the reference plugin's Settings trees gain the `settings.reduce-motion` row and nothing else;
  - the demo pack's data is unchanged;
  - its `AGENT-GUIDE.md` names the stage plugin.
- **Docs.** A stage plugin format reference page. `GLOSSARY.md` gains **plugin kind**, **stage plugin**, **reference stage**, **look** and **ambient loop**.

## 15. Amendments

**On this page's merge**, each with a dated pointer here:

- [Plugin family §3 and §9](plugin-family.md#3-stage-plugin): positions, the preview's flags and the order of kinds are settled. S3's blur becomes pre-blurred images. S3's script-chosen ambients become `fx` toggles.

**On the build's merge**, because they describe built behaviour:

- the [dialogue DSL](content-format.md#3-dialogue-dsl-unmei): `at`, `with`, `fx` and `hide all`;
- [pack layout](content-format.md#2-pack-layout): `stage/`;
- [ADR 0006](adr/0006-save-slots-on-disk-format-and-version-policy.md): version 3;
- [ADR 0007](adr/0007-settings-file-beside-the-pack.md): `play.reduce_motion`;
- [UI plugin spec §6](ui-plugin-spec.md#6-motion-r10): Reduce motion holds UI loops;
- the [check's rule-id table](check-preview-spec.md#4-rule-ids-c3);
- [Keiko](keiko-spec.md): the control id and `expect sprite … at`;
- the [Settings page](title-and-menu.md);
- the [contract map](architecture.md#contract-map).

## 16. Validation rules (the build's test list)

1. A pack with no `stage/` draws exactly as today: same positions, layers and instant changes, with no new finding.
2. Each of the five positions places a sprite at its x, y, scale and layer. A missing position is `stage.parse`.
3. A sprite placed with `at` keeps its position through pose changes, and leaves it only through `at`, `hide` or `hide all`.
4. Unplaced sprites follow the `auto` arrangement among themselves, whatever is placed.
5. Two sprites at one position are both drawn. `stage.position.shared` warns only within a straight run.
6. `flip` mirrors sprites at its position, and an NPC's `flip: false` opts out.
7. `hide all` hides every sprite and leaves the background, ambients and look. An NPC with id `all` is `pack.npc`.
8. A save holds positions, toggled ambients and the look as version 3. Version 1 and 2 saves load unplaced, and a version 4 save is refused.
9. `fit`, `image`, the treatment fields and `vignette` change the background. The gallery still shows the pack's image.
10. The stage shader with neutral values draws pixel-identical to a plain sprite, and a sepia look desaturates.
11. A look survives a `bg` change and a scene jump, and a new look replaces it.
12. Focus applies only during a matched say-line, never during narration, choices or menus.
13. `appear`, `hide` and `move` play their tracks, a pose change is instant, and `stage.motion.rest` catches a track that doesn't start or end at rest.
14. `bg <id>` plays the default transition, `with` picks one, and an unknown name is `stage.transition.unknown`.
15. Each `fx` kind does what §8 says. An unknown name, including in a pack with no stage plugin, is `stage.fx.unknown`. A wrong argument is `stage.fx.target`.
16. No `fx` moves the text box or a menu.
17. A key press finishes every running track at once, and auto's timing is unchanged.
18. Under skip, tracks cut to their end and loops keep running.
19. Reduce motion cuts tracks and holds ambient, idle and UI loops. It persists as `play.reduce_motion`, and every Settings tree draws `settings.reduce-motion`.
20. A track or loop with more than 3 flashes in a second is `stage.motion.flash`.
21. A broken stage plugin falls back to the reference stage while the UI plugin still loads.
22. Each §11 cap, the confinement rule and the PNG rule has a fixture.
23. `--preview` writes `stage-positions.png` and one `stage-bg-<id>.png` per entry.
24. Keiko's `expect sprite … at` passes and fails as it should.
25. The Gothic mood passes `--check` with no finding of its own, and the reference plugin and the demo pack change only as §14 says.

## 17. Out of scope

- Event CGs, layered sprites, panning across a wide background and hiding the text box.
- Runtime blur, wipes and other masked transitions.
- Frame-swapping blinks or lip flap.
- Off-screen positions.
- Language packs, which get their own spec.
