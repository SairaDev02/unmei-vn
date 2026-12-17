---
title: UI sounds and speaker style — build-ready spec
summary: The build-ready spec for a UI plugin's interface sounds and per-speaker style, covering sound events, speakers, pace, voice blips and the check.
keywords:
  - presentation-surface
  - audio
  - pack-validation
  - settings-file
  - text-skip
---
# UI sounds and speaker style — build-ready spec

**Status (2026-12-17).** **Built.** Both slices are built on `spec/297-ui-sounds-speaker-style`, which opens one pull request to `main`: the interface-event prefactor, the `sounds` map, the `speakers` map, pace, voice blips, the Voice blips setting, the suggested text speed, the check and the preview all ship. This page turns the accepted [plugin family requirements](plugin-family.md#4-ui-sounds-and-speaker-style) U1–U7 into a build-ready spec. The decisions marked *decided 2026-12-14* come from the maintainer's requirements review on [issue #13](https://github.com/SairaDev02/unmei-vn/issues/13).

**What this spec covers.** Additions to the [UI plugin format](ui-plugin-spec.md), not a new kind: interface sounds in `plugin.ron`, per-speaker style in `tokens.ron`, a suggested text speed, and a Voice blips setting. Every addition is optional, so the format stays at version 1 and every existing plugin loads and sounds as before.

**Two build slices** (*decided 2026-12-14*):

1. **Sounds** (§1–§3): the interface-event prefactor, the `sounds` map, the eleven events and the reference default.
2. **Speaker style** (§4–§8): the `speakers` map, pace, voice blips, the Voice blips setting, the suggested text speed, and the speaker check and preview.

Done when §14's rules pass.

---

## 1. Interface events (U1, U3, U4)

*Decided 2026-12-14: one fixed list; each event sounds the same on every surface.*

**The prefactor.** Every site below sends one **interface event** message, and one system turns each message into a sound. No site calls the audio channel itself. Tests assert the events sent; real playback is not verified.

| Event | Fires when |
|---|---|
| `choice.pick` | A choice option is picked, by key or pointer. |
| `focus.move` | Focus moves to another control on any surface, choice options included. Not on the first focus a surface sets when it opens. |
| `control.press` | A control is activated and none of the events below names that activation. |
| `menu.open` | The Esc menu opens over play. |
| `menu.close` | The Esc menu closes back to play. |
| `menu.back` | A view goes back one level: Settings, Gallery, Timeline or a title door back to its origin. |
| `confirm.show` | A confirm dialog appears. |
| `line.advance` | A say-line advances, by a press or by auto. Never while text skip runs (U4). |
| `decision.resolve` | An NPC decision resolves, by the model or by its fallback. |
| `save.done` | A save is written. A failed save is silent. |
| `load.done` | A load completes. A failed load is silent. |

- **One event per activation.** An activation fires the most specific event in the table, and `control.press` only when none applies. `save.done` and `load.done` fire on completion, after the press's own event.
- **The title sounds** (U3). Events fire on every surface a plugin restyles, the title and its doors included. The title's music rule is unchanged: no BGM until play.
- **Skip** (U4). While text skip runs, `line.advance` and voice blips (§5) don't play. Auto plays them. Other events are unaffected.

## 2. Declaring sounds (U2)

*Decided 2026-12-14: an optional `sounds` map in `plugin.ron`.*

```ron
(
    format_version: 1,
    name: "Gothic",
    sounds: {
        "choice.pick": "sfx/pick.ogg",
        "focus.move": "sfx/tick.ogg",
        "menu.open": "sfx/open.ogg",
    },
)
```

- **Keys** are §1's event names. Any other key is `ui.sound.unknown`.
- **Values** are `.ogg` files inside `ui/`, under the plugin's confinement and caps (§9).
- **An unset event keeps the reference default** (*decided 2026-12-14*). The reference plugin sets `choice.pick` to the pack's `assets/audio/sfx_select.ogg` when that file exists, and nothing else. A plugin's `choice.pick` replaces it. Every other unset event is silent, so a plugin with no `sounds` sounds exactly as today. This is a per-event default, a separate rule from a failed plugin falling back as a whole ([UI plugin spec §8](ui-plugin-spec.md#8-findings-and-the-plugin-outcome-r14-r15-r21)).
- **The channel.** Every interface sound and voice blip plays on the SFX channel, under the player's master, SFX and mute (*decided 2026-12-14*).
- **Overlap** (*decided 2026-12-14*). Each event has at most one sound playing. When it fires again, the new sound replaces the old. Different events overlap. Voice blips count as one event of their own.

## 3. Sound files

- **Ogg Vorbis only.** The check reads each file's Ogg capture pattern and Vorbis identification header. A file that is not Ogg Vorbis is `ui.sound.format`. The engine takes no audio decoder, so the check doesn't decode the stream (*decided 2026-12-14*).
- **No duration cap.** Sound files count toward the plugin's existing file caps (§9).

## 4. Per-speaker style (U5, U7)

*Decided 2026-12-14: a `speakers` map in `tokens.ron`.*

```ron
speakers: {
    "ace": (
        name_color: "{colors.accent}",
        name_face: "{typography.speaker-ace}",
        tab: "name-tab-ace",
        prose_color: "{colors.ink}",
        pace: 1.5,
        blip: "sfx/blip-ace.ogg",
    ),
    "Narrator": (prose_face: "{typography.prose-italic}", pace: 1.2),
},
```

| Field | Type | Effect |
|---|---|---|
| `name_color` | colour token reference | The speaker slot's colour. |
| `name_face` | typography token reference | The speaker slot's typography. |
| `tab` | a `components` token name | The component the name tab draws with, in place of `name-tab`: its fill, border, radius and any image. This is U5's ornament. |
| `prose_color` | colour token reference | The prose slot's colour. |
| `prose_face` | typography token reference | The prose slot's typography. |
| `pace` | number, 0.5 to 2.0 | §5. |
| `blip` | `.ogg` file inside `ui/` | §6. |

- **Every field is optional.** An unset field keeps the slot's own token. References resolve like any token reference; an unknown one is `ui.token.unknown`.
- **The key** uses the engine's speaker match, as the authoring profile's voices do ([authoring profile spec §2](authoring-profile-spec.md#2-the-style-guide-and-voices-a2)). A key resolves to the NPC whose id or `name` it equals, ignoring case, and otherwise stands for the raw speaker text. Two keys that resolve to one speaker are `ui.speaker.invalid`.
- **Narrator** has no name tab. A Narrator entry may set the prose fields, `pace` and `blip`. A name-tab field on it is the warning `ui.speaker.no_tab` and has no effect.
- **An unmatched key**, one no say-line's speaker matches in any scene, is the warning `ui.speaker.unmatched`. The style stays live, so it may be written ahead of its scenes.
- **Cap.** At most 128 entries (*decided 2026-12-14*); more is `ui.cap`.

## 5. Pace (U6)

- **`pace` multiplies the time per character.** 2.0 reveals at half the player's speed, 0.5 at twice it, and the default is 1.0. A value outside 0.5–2.0 is `ui.speaker.invalid` (*decided 2026-12-14*).
- **Instant stays instant** for every speaker.
- **Auto** (*decided 2026-12-14*) waits for the reveal to finish, so a slow speaker delays it. The 2.0 s dwell after the reveal is the same for every speaker.

## 6. Voice blips (U5)

- **One blip per revealed character** that is not whitespace or Unicode punctuation (general category P, which includes `。` and `、`), at most one every 50 ms (*decided 2026-12-14*). At fast speeds the blips thin out instead of buzzing. There is no syllable detection, which amends U5's "or syllable".
- **No reveal, no blip.** At Instant, while text skip runs, and for a line completed by a press, no further blips play.
- **The Voice blips setting** (§7) silences blips and leaves every other interface sound playing.
- `line.advance` and the next line's first blip may play together.

## 7. The Voice blips setting

*Decided 2026-12-14.*

- **A Settings toggle, on by default**, in the audio group of Settings, reached from the Esc menu and the title's door. Its control is `settings.voice-blips`, which joins [Keiko's control table](keiko-spec.md#32-control-ids-k10). It is drawn like `settings.mute`, with its own copy key `settings.voice-blips`, whose reference value is `Voice blips`.
- **Required only when the plugin blips.** `settings.voice-blips` is a required control of the `settings` and `title-settings` surfaces only when some `speakers` entry sets `blip`. A tree that then leaves it out is `ui.slot.missing`. Otherwise it's optional, so every existing plugin stays valid. The reference plugin always draws it.
- **The settings file** gains `audio.voice_blips`, default `true`, written only when `false` ([ADR 0007](adr/0007-settings-file-beside-the-pack.md); additive, no version change).

## 8. The suggested text speed

*Decided 2026-12-14: the player's default stays Instant.*

- **`plugin.ron` may set `text_speed`** to one ladder step: `instant`, `fast`, `normal`, `slow` or `slowest`. Any other value is `ui.parse`.
- **It applies only to a player who has never set text speed.** The player's own choice always wins.
- **The settings file records the choice.** `play.text_speed` is written once the player sets it, Instant included, and a missing key means never set. A `play` section written before this change that holds `text_speed` counts as set.
- **Known limit.** A player who chose Instant before this change, in a file with no `play` section, looks like one who never set it, so a plugin's suggestion applies to them once. Setting Instant again stores it.

## 9. Confinement and caps

Sounds and speakers join the [UI plugin's confinement and caps](ui-plugin-spec.md#7-confinement-and-caps-r13) (R13, amended by the family's U2):

| Limit | Value |
|---|---|
| Sound and blip files | `.ogg`, inside `ui/`, counted in the existing 256 files, 16 MiB per file and 64 MiB total |
| `speakers` entries | 128 |
| Events in `sounds` | the eleven of §1 |

A path outside `ui/` is `ui.path.escape`, and an unreadable file is `ui.file.read`, as for fonts and images.

## 10. The check and the preview

- **Contrast per speaker** (U5, R22; *decided 2026-12-14*). The check lays out the `play` surface once per `speakers` entry, with that speaker's colours, faces and tab, and runs the existing contrast and text-size rules. A failure is `ui.contrast` or `ui.text.size` at `tokens.ron` `speakers.<key>`.
- **Speaker warnings** (`ui.speaker.unmatched`, `ui.speaker.no_tab`) never fail the pack.
- **The preview** (*decided 2026-12-14*) writes `play-speaker-<key>.png` per `speakers` entry beside today's images, showing a sample line in that speaker's style. The key is lowercased, and every character other than `a`–`z` and `0`–`9` becomes `-`. A name that repeats takes `-2`, `-3` and so on, in key order. Sounds aren't previewed.

## 11. Rule ids

Each joins the [check's rule-id table](check-preview-spec.md#8-output-and-exit-codes-c3):

| Rule | Severity | Meaning |
|---|---|---|
| `ui.sound.unknown` | error | A `sounds` key that names no event. |
| `ui.sound.format` | error | A sound or blip file that is not Ogg Vorbis. |
| `ui.speaker.invalid` | error | A `pace` outside 0.5–2.0, or two keys resolving to one speaker. |
| `ui.speaker.unmatched` | warning | A `speakers` key no say-line matches. |
| `ui.speaker.no_tab` | warning | A name-tab field on Narrator. |

Existing ids cover the rest: `ui.parse`, `ui.cap`, `ui.path.escape`, `ui.file.read`, `ui.token.unknown`, `ui.slot.missing`, `ui.contrast` and `ui.text.size`.

## 12. Fixtures, the showcase and the docs

- **Fixture packs** beside the `ui-*` check fixtures, one per new rule id, plus one plugin whose `speakers` sets a blip and whose Settings tree leaves out `settings.voice-blips`.
- **The showcase** (*decided 2026-12-14*). One mood fixture, Gothic, gains a sound set (slice 1) and styles for Ace and Narrator with a blip (slice 2). Its Ogg files are generated once by a script in the repository and committed; the script's header records the tool it needs. The gates never run the script. The reference plugin keeps only `sfx_select`.
- **The gate.** The check gate runs over each new fixture and the Gothic mood. The preview gate renders Gothic's `play-speaker-*` images.
- **Docs.** The [UI plugin format reference](ui-plugin-format.md) gains `sounds`, `text_speed`, `speakers` and `settings.voice-blips`. The demo pack's `AGENT-GUIDE.md` names them. `GLOSSARY.md` gains **interface event**, **speaker style** and **voice blip**.

## 13. Amendments

**On this page's merge**, each with a dated pointer here:

- [Plugin family §9](plugin-family.md#9-left-to-the-spec): pace and auto, the Instant default and the order of kinds are settled here.
- [UI plugin spec §16](ui-plugin-spec.md#16-out-of-scope): sounds and per-speaker style are specified here.

**On the build's merge**, because they describe built behaviour: [Plugin family U5](plugin-family.md#4-ui-sounds-and-speaker-style) (blips per character, not syllable); the [audio contract](slice-save-audio.md) (`sfx_select` is the reference plugin's default); [Title](title-and-menu.md#title) (interface sounds may play on the title); [ADR 0007](adr/0007-settings-file-beside-the-pack.md) (`audio.voice_blips`, and `play.text_speed` written once set); the [check's rule-id table](check-preview-spec.md#4-rule-ids-c3); [Keiko's control table](keiko-spec.md#32-control-ids-k10); the [contract map](architecture.md#contract-map) row, which drops "not built".

## 14. Validation rules (the build's test list)

1. A plugin with no `sounds`, `speakers` or `text_speed` loads, draws and sounds exactly as today, with no new finding.
2. Each §1 event is sent once at its site, the title's included, and `control.press` only where no other event applies.
3. While text skip runs, no `line.advance` and no blip is sent. Auto sends `line.advance`.
4. A plugin's sound plays for its event. An unset `choice.pick` plays `sfx_select.ogg` when present. Every other unset event is silent.
5. A second firing of an event replaces its playing sound, and two different events overlap.
6. `ui.sound.unknown` and `ui.sound.format` each have a fixture, and each fails the plugin.
7. The `speakers` fields restyle the speaker slot, the prose slot and the name tab, and an unset field keeps the slot's token.
8. A key matches by NPC id, by NPC `name` and by raw speaker text, Narrator included. Two keys resolving to one speaker are `ui.speaker.invalid`.
9. `pace` scales the time per character within 0.5–2.0. Outside it is `ui.speaker.invalid`. Instant stays instant. Auto's dwell is 2.0 s for every speaker.
10. Blips skip whitespace and Unicode punctuation and never come closer than 50 ms apart. None plays at Instant, under skip, or with Voice blips off.
11. `settings.voice-blips` toggles blips alone, persists as `audio.voice_blips`, and is required only in a plugin that blips.
12. A plugin's `text_speed` applies to a player who never set one, and never to one who did, Instant included.
13. Each per-speaker contrast or text-size failure is reported at `speakers.<key>`.
14. `ui.speaker.unmatched` and `ui.speaker.no_tab` are warnings, and the check exits 0 on warnings alone.
15. The 129th `speakers` entry is `ui.cap`. Sound files count toward the file caps.
16. `--preview` writes one `play-speaker-<key>.png` per entry, with the file-name rule of §10.
17. The Gothic mood passes `--check` with no finding, and the reference plugin and the demo pack are unchanged.

## 15. Out of scope

- Per-surface sounds, and sounds on tree nodes.
- A duration cap, or decoding audio in the check.
- A Voice volume slider; blips use the SFX slider and the Voice blips toggle.
- Syllable-aware blips.
- Changing the default text speed.
- Previewing sounds or animation.
