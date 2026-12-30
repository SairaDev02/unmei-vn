---
title: Stage plugin format reference
summary: The stage plugin format and its stage.ron fields — positions, backgrounds, looks, focus, motion, effects, loops, caps and rules.
keywords:
  - presentation-surface
  - content-pack
  - dialogue-dsl
  - pack-validation
  - save-slots
  - settings-file
---
# Stage plugin format reference

A pack defines its stage with a stage plugin: the optional `stage/` folder holding `stage.ron` and the PNG images it names. This page is the reference for that format. The rules and the reasons behind them are in [the stage plugin spec](stage-plugin-spec.md), which owns the behavior.

With no `stage/` folder, the player draws the [reference stage](#10-reference-stage), as it did before the plugin existed. A stage plugin with any error is not used: the reference stage draws instead, the pack still plays, the UI plugin still loads and `--check` reports every error. Warnings never fail the plugin or the pack.

## 1. The folder and files

| Path | Required | Holds |
| --- | --- | --- |
| `stage/stage.ron` | yes | The format version and the stage description: positions, backgrounds, tracks, effects, looks, ambients and transitions. |
| `stage/<id>.png` | no | The PNG images that `backgrounds` and `ambients` entries name. |

A pack with a `stage/` folder and no `stage.ron` fails the plugin with `stage.file.read`. Every other file in the folder is an image: its name must end `.png`, in either case, and its bytes must be a PNG (`stage.image.format`). A file the check cannot read is `stage.file.read`.

Every path that `stage.ron` names is relative and stays inside `stage/`. An empty path, an absolute path, a path naming `..`, or a symlink that leaves the folder or the pack is `stage.path.escape`, and no file outside `stage/` is read. An `image` path that is not listed as a file in the folder is `stage.file.read`.

The format version is matched exactly: `format_version` must be `1`, and any other value is `stage.version`. Malformed RON, a non-UTF-8 file, a field the format does not take, a missing or invalid field, or a missing one of the five positions is `stage.parse`.

Each cap is an error (`stage.cap`) whose limit is inclusive, so a value at the limit passes and the next value fails:

| Cap | Limit |
| --- | --- |
| Files in `stage/` | 256 |
| One file | 16 MiB |
| All files together | 64 MiB |
| Image size | 4096 × 4096 px |
| `npcs` entries | 128 |
| `backgrounds` entries | 128 |
| `effects`, `transitions`, `ambients`, `looks` entries | 64 each |
| Keyframes in one track or loop | 64 |
| One track's duration | 10 s |

## 2. Positions, `auto` and `npcs`

Coordinates are pixels in the 1280×720 stage, with the origin at the centre, x positive to the right and y positive up.

`positions` is required and must place all five fixed positions: `far_left`, `left`, `center`, `right` and `far_right`. Each position takes `x`, `y`, `scale` and `layer`, plus an optional `flip` that defaults to `false`. A higher `layer` draws in front, and equal layers draw in NPC-id order. A position with `flip: true` mirrors every sprite placed there, horizontally around the sprite's centre, except an NPC whose `npcs` entry opts out.

`auto` is required and takes `spacing`, `y`, `scale` and `layer`. Unplaced sprites use it: they are arranged among themselves in NPC-id order, centred on x = 0, ignoring placed sprites, and never flipped.

`npcs` is optional and keyed by NPC id. Each entry is a field map, or `()` for the defaults, and takes:

| Field | Content |
| --- | --- |
| `offset` | `(x: <pixels>, y: <pixels>)`, both defaulting to 0. Added to every named position, not to `auto`. |
| `flip` | A bool, default `true`. `false` opts the NPC out of mirroring at flipped positions. |
| `idle` | A loop (section 7) that runs on the sprite while it is on stage. |

A key that names no NPC in the pack is a warning, `stage.npc.unknown`. An NPC with no entry takes no offset, mirrors at flipped positions and has no idle loop.

A script places a sprite with `sprite <npc_id> <pose> at <position>` or leaves it unplaced with `sprite <npc_id> <pose>`. A placed sprite keeps its position through a later `sprite` line without `at`; it leaves the position only through another `at`, `hide` or `hide all`. An unknown position name is `pack.scene.syntax`. Two sprites placed at one position in one straight run of lines (no label, jump, `if`, `else` or `choice` between them) both draw and the check warns `stage.position.shared`.

The reference stage places the five positions at x = −480, −240, 0, 240 and 480, all at y = −120, scale 1, layer 0 and no flip. Its `auto` arrangement is spacing 240, y −120, scale 1 and layer 0.

## 3. Backgrounds

`backgrounds` is optional and keyed by background id. Each entry is `()` for every default or a field map:

| Field | Default | Meaning |
| --- | --- | --- |
| `fit` | `stretch` | `cover` preserves the aspect and crops, `contain` preserves it and letterboxes on the stage's clear colour, and `stretch` fills 1280×720. |
| `image` | none | A PNG inside `stage/` drawn instead of `assets/backgrounds/<id>.png`. This is how blur works: the author ships a pre-blurred copy. The gallery still shows the pack's own background. |
| `tint` | white (all channels 1) | sRGB `(r, g, b, a)`, each channel from 0 to 1, multiplied into the image. |
| `brightness` | 1 | A finite multiplier on every channel. |
| `saturation` | 1 | A finite saturation factor; 0 is greyscale and 1 is unchanged. |
| `vignette` | 0 | A strength from 0 to 1. The player generates the gradient once. |
| `ambient` | none | Names of loops from `ambients` (section 7) that run while this background shows. |

A key that no script's `bg <id>` uses is a warning, `stage.background.unknown`. A background with no entry draws with every default. The paint fields are drawn through the [stage shader](#4-looks-focus-and-the-stage-shader).

## 4. Looks, focus and the stage shader

One shared material draws the background, sprites and overlays with a `tint`, a `brightness` and a `saturation`. With neutral values (white tint, brightness 1 and saturation 1) it draws exactly as a plain sprite.

`looks` is optional and keyed by name. Each entry takes the background treatment fields only: `tint`, `brightness`, `saturation` and `vignette`, each optional with the same defaults and ranges as in section 3. A look applies on top of the background's own treatment and covers the background, sprites and overlays. Only one look is active at a time. A `look_on` effect switches one on, replacing the active look, and a `look_off` effect switches the active look off. A look stays active through background changes and scene jumps until it is switched off or replaced, and the save stores it.

`focus` is optional and takes `(brightness: <number>, saturation: <number>)`, both finite. It applies to every sprite except the speaking one only while a say-line whose speaker matches a sprite on stage is shown. The match uses the engine's [speaker match](../GLOSSARY.md#authoring): an NPC whose `name` equals the speaker text, else the NPC whose id equals it ignoring case, evaluated on the source speaker text. Narration, an unmatched speaker, a choice, a decision and every menu leave all sprites unfocused. The reference stage defines no focus, so every sprite stays neutral.

## 5. Tracks and transitions

`tracks` is optional. A keyframe track is one of the shared [UI plugin keyframe](ui-plugin-spec.md#6-motion-r10) runs: `duration_ms` from 0 to 10000, `easing` of `"linear"` or `"ease-in-out"`, and `keyframes`, a list of at most 64 frames. A keyframe takes `opacity` from 0 to 1, `x`, `y`, `scale` and `rotation_deg`. A property it leaves out stays neutral: opacity 1, x 0, y 0, scale 1 and rotation 0. Frames are evenly spaced over the duration. A pose change swaps instantly.

| Track | Shape | Rule |
| --- | --- | --- |
| `appear` | A keyframe track | Must end at rest (its last keyframe neutral). Plays when a sprite first enters the stage. |
| `hide` | A keyframe track | Must start at rest (its first keyframe neutral). The sprite is removed at its end. |
| `move` | `(duration_ms: <int>, easing: "<easing>")`, no keyframes | A placed sprite slides from its old position to its new one over the duration. |

A violating rest rule is `stage.motion.rest`. Every track and loop is judged for flashes with the [UI plugin's flash definition](ui-plugin-spec.md#6-motion-r10): more than 3 flashes in one second is `stage.motion.flash`, and a track shorter than a second counts its whole length.

`transitions` is optional and keyed by name. Each entry takes `from` and `to`, both keyframe tracks: `from` draws the old background leaving and `to` draws the new one entering, over the stage's clear colour. They carry the same keyframe, duration and flash caps but no rest rule. `default_transition` is an optional name that must be defined in `transitions`; otherwise the plugin fails with `stage.transition.unknown`.

A `bg <id>` line plays `default_transition` when the plugin names one, and `bg <id> with <name>` plays `name`. Any `with` naming no transition in the loaded plugin is `stage.transition.unknown`. A pack with no loaded stage plugin defines no transition, so every `with` is unknown. With no transition defined, the background changes instantly, as the reference stage does.

## 6. Effects

`effects` is optional and keyed by effect name. Every entry has a `kind`, read first, from the six kinds below. Any other kind, a missing target or target field, an unknown target name or an extra field is `stage.parse`.

| `kind` | Script form | Entry fields | What it does |
| --- | --- | --- | --- |
| `stage` | `fx <name>` | A keyframe track, and optional `color: (r, g, b, a)` with each channel from 0 to 1 | Without `color`, a track on the whole stage. With `color`, a full-stage colour layer whose alpha is `color.a * (1 - opacity)`: opacity 0 shows the colour and the neutral keyframe (opacity 1) is invisible. |
| `sprite` | `fx <name> <npc_id>` | A keyframe track | A track on one sprite. |
| `ambient_on` | `fx <name>` | `ambient: "<ambient name>"` | Starts the named ambient loop. |
| `ambient_off` | `fx <name>` | `ambient: "<ambient name>"` | Stops the named ambient loop. |
| `look_on` | `fx <name>` | `look: "<look name>"` | Switches the named look on, replacing the active look. |
| `look_off` | `fx <name>` | None beyond `kind` | Switches the active look off. |

A `stage` or `sprite` track must end at rest (`stage.motion.rest`), and takes the same keyframe, duration and flash caps as a track. `color` belongs to a `stage` effect only. An `ambient_on` or `ambient_off` target must name an entry in `ambients`, and a `look_on` target must name an entry in `looks`; an unknown target is `stage.parse`.

An `fx` name that the loaded stage plugin does not define is `stage.fx.unknown`, including when the pack has no stage plugin or its plugin failed. A missing or extra NPC argument for the kind is `stage.fx.target` as an error: `stage`, `ambient_on`, `ambient_off`, `look_on` and `look_off` take no NPC argument, and `sprite` takes exactly one. A `sprite` effect naming an NPC that is not on stage within a straight run of lines is a warning with the same rule, `stage.fx.target`.

Under the reference stage, or when the stage plugin failed, every `fx` does nothing visible. Effects move only the stage: the text box and every menu stay still.

## 7. Ambients and idle loops

`ambients` is optional and keyed by name. Each entry names an `image` inside `stage/` and a loop: `period_ms` (a whole number of milliseconds, at least 400), `easing` of `"linear"` or `"ease-in-out"`, and `keyframes` (at most 64 frames) using the same frame properties as a track. A period under 400 ms is `stage.parse`. A loop repeats forever from its first keyframe, with the last keyframe closing back to the first and the keyframes evenly spaced over the period, and takes the keyframe and flash caps.

An ambient loop draws its PNG stretched across the stage above every sprite and below the text box. It runs while a background whose `ambient` list names it shows, or after an `ambient_on` effect until an `ambient_off`. The ambient set an `ambient_on` toggled is saved in the stage snapshot.

An NPC's `idle` is the same loop shape and rules. It poses that NPC's sprite while the sprite is on stage. Ambient and idle loops both run on real time, so they keep running under the presentation pause.

## 8. Motion, skip, Reduce motion and saves

- **Never blocking.** No track or loop gates input or delays auto mode. A key press finishes every running track at once and advances as today. Loading a save, starting New Game, restarting a scene or returning to the title shows end states without replaying tracks; a background-tied ambient starts with its background.
- **Skip.** While text skip runs, every track cuts to its end. Ambient and idle loops keep running.
- **Reduce motion.** The player's Reduce motion setting is stored as `play.reduce_motion`, off by default. When it is on, every stage track cuts to its end, and ambient, idle and UI loops are held at their first keyframe. Every UI plugin's Settings trees must draw the `settings.reduce-motion` row, or the plugin fails with `ui.slot.missing`.
- **Saves.** The staging snapshot stores each placed sprite's position, the toggled ambient names and the active look name. The save format is version 3: version 1 and 2 saves load with every sprite unplaced, no ambient toggled and no look, and a version 4 save is refused as a newer version. A save naming a position, ambient or look the current stage plugin lacks loads with that name dropped and one log line.

## 9. Rule ids

Each rule id joins the [check's rule-id table](check-preview-spec.md#4-rule-ids-c3). Errors fail the stage plugin; warnings never fail the plugin or the pack.

| Rule | Severity | Meaning |
| --- | --- | --- |
| `stage.file.read` | error | A file in `stage/` cannot be read, including a `stage/` folder with no `stage.ron`, or an `image` path that is not a file in the folder. |
| `stage.parse` | error | Invalid RON, a non-UTF-8 file, a field the format does not accept, an invalid or missing field, a missing one of the five positions, a loop period under 400 ms, a bad target or a bad loop. |
| `stage.version` | error | A `format_version` other than 1. |
| `stage.path.escape` | error | A path that is empty, absolute, names `..` or resolves outside `stage/` through a symlink. |
| `stage.cap` | error | A cap in section 1 exceeded. |
| `stage.image.format` | error | A file in `stage/` without a `.png` name, or a file whose bytes are not PNG. |
| `stage.motion.rest` | error | A track that must start or end at rest does not. |
| `stage.motion.flash` | error | More than 3 flashes in one second. |
| `stage.fx.unknown` | error | A script's `fx` names no effect of the loaded stage plugin, including with none. |
| `stage.fx.target` | error, or warning off stage | A missing or extra NPC argument for the effect's kind, or a `sprite` effect on an NPC not on stage in the straight run. |
| `stage.transition.unknown` | error | A `with` naming no transition in the loaded plugin, or a `default_transition` naming no `transitions` entry. |
| `stage.npc.unknown` | warning | An `npcs` key that names no NPC in the pack. |
| `stage.background.unknown` | warning | A `backgrounds` key no script's `bg <id>` uses. |
| `stage.position.shared` | warning | Two sprites placed at one position in a straight run of lines. |

An NPC id `all` is reserved: an NPC file `npcs/all.ron` fails the pack with `pack.npc`. An unknown position on a `sprite ... at` line is `pack.scene.syntax`.

## 10. Reference stage

The reference stage is the built-in stage the player draws when a pack has no `stage/` folder, or when its stage plugin failed. It draws a 1280×720 background stretched to the frame, places the five positions at x = −480, −240, 0, 240 and 480 with y = −120, scale 1, layer 0 and no flip, and arranges unplaced sprites with spacing 240, y −120, scale 1 and layer 0. It defines no per-NPC entries, no looks, no focus, no effects and no loops, cuts between backgrounds, and enters or hides sprites and slides placed sprites instantly. A pack with no stage plugin plays and checks exactly as before it existed.

## 11. Preview frames

A pack with a loaded stage plugin adds two frame kinds to `--preview DIR`:

- `stage-positions.png`: one sprite at each of the five positions with the play frame. The sprite comes from the first `sprite` line in scene-id and line order, or the first NPC in id order with the `neutral` pose when the pack has no sprite line.
- `stage-bg-<id>.png`, one per `backgrounds` entry: that background with its fit, treatment, vignette and ambient overlays at their first keyframe, with toggled ambients and the active look cleared and no sprites. The gallery still draws the pack's own background image for an overridden id.

The frame names follow the [speaker frames' rule](ui-sounds-speaker-style-spec.md#10-the-check-and-the-preview): lowercased, with every character outside `a`–`z` and `0`–`9` becoming `-`, and repeated names suffixed `-2`, `-3` and so on. The frames are still frames, so the preview takes no Reduce motion flag. A pack with no loaded stage plugin writes neither frame kind.
