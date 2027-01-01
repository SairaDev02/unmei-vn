# Agent guide: working on an Unmei content pack

This file is for an AI coding agent helping an author edit this pack. It points at the files that
matter and the ways to check a change. It does not replace the format documentation: the Guide
carries [Write your first pack](https://github.com/SairaDev02/unmei-vn/blob/v0.3.1/docs/guide/write-your-first-pack.md) and the content format
overview, which [the Guide's home page](https://github.com/SairaDev02/unmei-vn/blob/v0.3.1/docs/guide/README.md) links.

## Pack layout

| Path | What it is | Edit by hand? |
|---|---|---|
| `pack.ron` | Manifest: `name`, `entry` scene and the optional `tagline`, `title_backdrop` and ordered `scenes` list | Yes |
| `state.ron` | The state keys scenes and decisions may read and set, with their declared kinds | Yes |
| `scenes/<id>.unmei` | One scene per file in the line-oriented DSL. The scene id is the filename stem | Yes, or `unmei author draft` for prose |
| `npcs/<id>.ron` | One NPC: identity plus decision configs | Prefer `unmei author npc` |
| `assets/backgrounds/<id>.png` | A background, referenced as `bg <id>` or from the manifest's `title_backdrop` | Replace the file and keep the name |
| `assets/sprites/<npc>/<pose>.png` | A sprite pose, referenced as `sprite <npc> <pose>` | Replace the file and keep the name |
| `assets/audio/<id>.ogg` | Music and sound, referenced as `play <id>` and `stop <id>` | Replace the file and keep the name |
| `pack.glossary.md` | Optional pack-local terms, which the CLI sends to the model | Yes |
| `author/profile.ron` | Optional authoring profile: the style guide, the voices and the lint rules | Yes |
| `author/style.md`, `author/voices/<key>.md` | The prose the profile names: one style guide and one file per voice | Yes |
| `stage/stage.ron` | Optional stage plugin: the `stage/` folder holds the stage manifest and its PNG images | Yes |
| `tests/<id>.keiko` | One Keiko case of steps and assertions, run offline by `unmei-play --take` | Yes |
| `AGENT-GUIDE.md` | This file: notes for an agent, never loaded as content | No |

## Write the authoring profile

`author/` is optional. It holds the guidance a draft sends to the model and the rules that lint a
say-line. A pack without it drafts and checks with no profile at all, and `pack.ron` gains no field.
The format is in
[the authoring profile spec](https://github.com/SairaDev02/unmei-vn/blob/v0.3.1/docs/authoring-profile-spec.md).

- **One manifest.** `author/profile.ron` states `format_version: 1`, names the style guide, keys
each voice and lists the rules. Every field but the format version is optional, and a field the
format does not take is a parse error.
- **One style guide.** The file `style_guide` names, `author/style.md` in this pack, carries the
voice, register and prose rules for the whole pack. `unmei author draft` sends it on every run.
- **One file per voice.** A voice describes how one speaker talks. Its key is the NPC id or display
  name (ignoring case), or the speaker text itself when no NPC exists. In this pack, `ace` keys
  Ace. Each voice gives either `file` or `text`, and may add `samples` of example say-lines. A key
  that no say-line matches is a warning, so a voice may be written before its scenes.
- **Rules of five kinds.** `max_length`, `banned`, `speakers`, `punctuation` and `pattern`. A rule
may add a `speakers` filter and a `scenes` filter, and a rule set `in_check: false` shapes drafts
without linting hand-written lines. `Narrator` is always an allowed speaker.
- **A break is a warning.** `unmei-play <pack-dir> --check` lints every say-line with these rules
and reports a break as `author.lint.length`, `author.lint.banned`, `author.lint.speaker`,
`author.lint.punctuation` or `author.lint.pattern`, at the scene file and its line. Warnings alone
leave the exit code at `0`. An invalid profile is an error that fails the check, and
`unmei author draft` prints its findings and writes nothing until it is fixed.

This pack's profile is a working example with one rule of each kind, all satisfied by the scenes.
Ace's voice is in `author/voices/ace.md`. Her entry in `pack.glossary.md` holds the term alone,
because speaking style belongs in the voice file.

## Never touch

- The `demo-pack.*` sidecars **beside** the pack folder: save slots, settings, the read log and the
  session log. They are player state, not content, and a running player rewrites them.
- The API key. The CLI reads it from an environment variable, and the player keeps its own copy in
  the user config folder. Never write a key into the pack, into `unmei.author.ron` or into a commit.

## Check your work

- **List a scene's prose runs.** The command loads and checks the whole pack first, then prints the
  runs, and writes nothing:

  ```sh
  unmei author draft <scene> --list --pack <pack-dir>
  ```

- **Check the whole pack.** `unmei-play <pack-dir> --check` reports every load, authoring-profile
  and Keiko case finding in one pass. It prints one `<severity>: file:line: message [rule]` line per
  finding, then a summary. It runs no take, opens no window and never reads or writes pack sidecars
  or the user's key. Exit `0` means no error finding, `1` an error finding and `2` a usage error.
  Add `--format json` for one machine-readable document with each finding's severity and rule id.

- **Play the pack.** `unmei-play <pack-dir>` lists every load error on screen and in
  `<pack-dir>.log`, so a broken file is reported with its own `file:line`. A pack that loads plays,
  and without a key every `decide` point takes the author's fallback.

## Test the pack with Keiko

A case is one `tests/<id>.keiko` file in the pack folder. It starts with `keiko 1`, followed by
optional headers (`decide`, `setting`, `fixture`, `fault`, `dev`, `start`, `state`) and one step per
line. A step is a player intent, a raw input, a clock move, a `frame` or `click` or an `expect`
assertion. The player ignores `tests/` during play.

- **Run every case:** `unmei-play <pack-dir> --take` prints one result per case. Name an id after
  `--take` to run one. Exit `0` means every case passed, `1` means a take failed or a case was
  invalid and `2` means the command line was wrong.
- **Build a case one step at a time:** `--observe <id>` replays a case and prints what the player
  sees. `--step <id> "<step line>"` replays it, applies the step and appends the step only when it
  passed.
- **Explore every path:** `unmei-play <pack-dir> --explore --budget 10000` takes every choice option
  and every decision landing, then saves each finding as a runnable case under `tests/findings/`. Each
  saved finding fails until the pack is fixed, so keep it as a regression case. Add `--menus` to
  walk the menus instead: every arrow, `Tab`, `Enter` and `Esc` from each focus on each surface.
- **Look at the screen:** `frame [name]` writes the current frame as a 1280×720 PNG beside the pack,
  under `<pack-dir>.keiko/frames/<case>/`, and prints the path. The file stays after the run. `click <control>`
  presses a control by its role id and `click <x> <y>` presses a point, both through the player's own
  hit test. They need the software rasterizer, WARP on Windows and Mesa's llvmpipe on Linux, and fail
  with `keiko.render.unavailable` without it. `expect control <id> rect <x> <y> <w> <h> [±<t>]`
  checks where a control is laid out, within `t` pixels.
- **Read it from a script:** add `--format json` for one JSON document per run.
- **Offline unless asked:** a take needs no key. A `decide` header sets the landing a case asserts
  on, and every other decision takes the author's fallback. `--take --live` sends the unset ones to
  NanoGPT and needs `NANOGPT_API_KEY`.

The worked case in this pack is `tests/opening.keiko`, and the Guide page is
[Test your pack with Keiko](https://github.com/SairaDev02/unmei-vn/blob/v0.3.1/docs/guide/test-your-pack.md).
The rules are in [the Keiko spec](https://github.com/SairaDev02/unmei-vn/blob/v0.3.1/docs/keiko-spec.md).

## Preview the pack

A preview draws the pack on the software rasterizer and writes 1280×720 PNGs. You can inspect a
line or a whole scene without playing to it. It opens no window, needs no key and reads or writes no
pack sidecar or user key. Write the frames to a folder outside the pack.

- **Draw one line.** `--at SCENE:LINE` writes `<dir>/at-<scene>-<line>.png` at the park that line
  produces:

  ```sh
  unmei-play <pack-dir> --preview preview --at reunion:19
  ```

  The line must be a say-line, a `choice` or a `decide`. Any other line, or a line the picks cannot
  reach, reports `keiko.case.reference` and writes nothing.

- **Draw a scene.** `--scene ID` writes one PNG at every park the default picks meet, from the
  scene's first line until it leaves the scene, named `<dir>/scene-<id>-<line>.png`:

  ```sh
  unmei-play <pack-dir> --preview preview --scene first_meeting
  ```

- **Reach the branch you mean.** `--pick 2` takes the second option at the first choice, and
  `--pick 2,1` the second and then the first. A choice past the end of the list takes option 1.
  `--state FILE` merges a RON map over `state.ron`, so a line only one state reaches can be drawn:

  ```ron
  (affinity_level: "high",)
  ```

  ```sh
  unmei-play <pack-dir> --preview preview --at epilogue:10 --state high.ron
  ```

- **Draw every surface.** With no `--scene` and no `--at`, the preview renders the fixture states
  from fresh takes, one PNG per state. The states are `title-fresh`, `title-continue`,
  `title-settings`, `say`, `narration`, `choice`, `decision`, `scene-end`, `contents-<section>`,
  `still`, `legacy-picker` and `confirm-<kind>`:

  ```sh
  unmei-play <pack-dir> --preview preview
  ```

  A state this pack cannot reach, such as `say` when nobody but `Narrator` speaks, writes no file
  and is reported as a `preview.state.unreachable` warning naming the state. The Timeline's one
  confirm needs a `scenes` order in `pack.ron`, so it is the state a pack that declares none reports
  unreachable.

- The folder is created when missing, and a folder inside the pack is a usage error. A rerun
  overwrites the files it names and leaves every other file in the folder alone.
- Exit `0` means every frame was written or only `preview.state.unreachable` warnings occurred.
  Exit `1` means a finding or a pack that does not load, and `2` means a usage error. A machine
  without a software rasterizer (WARP on Windows or Mesa's llvmpipe on Linux) fails with
  `keiko.render.unavailable` before any frame.

## Restyle the pack's look

A pack may ship its own look as a UI plugin. Its `ui/` folder of RON trees and tokens replaces the
default look, surface by surface. A pack without `ui/` draws the reference plugin, so adding the
folder is the only step a restyle needs. The format, its rules and the table of what each surface
may place are in
[the UI plugin format](https://github.com/SairaDev02/unmei-vn/blob/v0.3.1/docs/ui-plugin-format.md)
and [its spec](https://github.com/SairaDev02/unmei-vn/blob/v0.3.1/docs/ui-plugin-spec.md).

- **Start from the reference.** `unmei-play <pack-dir> --export-ui` writes the embedded reference
  plugin into `<pack-dir>/ui/` and exits `0`. It writes nothing when `ui/` already holds files and
  exits `2`. Rename or delete the folder to start over. The player never opens a window for this.

  ```sh
  unmei-play demo-pack --export-ui
  ```

- **Edit the tokens first, the trees second.** `ui/tokens.ron` holds the color, typography, spacing,
  component, rounded and speaker tokens named by `{group.key}`. Each `ui/surfaces/<surface>.ron`
  holds one surface's tree, and any omitted surface keeps the reference plugin's tree.
  `ui/plugin.ron` declares the plugin's name, shipped fonts, shipped images and copy overrides.
  Deleting a surface file is the fastest way to fall back on one surface.

- **Add sounds, speaker styles and a text speed when you want them.** `ui/plugin.ron` takes an
  optional `sounds` map from the eleven interface events to `.ogg` files inside `ui/`. It also takes
  an optional `text_speed` (`instant`, `fast`, `normal`, `slow` or `slowest`) for players who have
  never set one. `ui/tokens.ron` takes an optional `speakers` map keyed by NPC id, NPC name or raw
  speaker text. Each entry accepts `name_color`, `name_face`, `tab` (a `components` token name),
  `prose_color`, `prose_face`, `pace` (0.5 to 2.0) and `blip` (an `.ogg` file inside `ui/`). A
  plugin whose `speakers` entry sets a `blip` must draw `settings.voice-blips` in its Settings
  trees. The reference plugin sets no `sounds`, `speakers` or `text_speed`, and draws
  `settings.voice-blips`.

- **Check it.** `--check` parses the plugin, runs every static rule, lays every surface out at
  1280×720 and judges the placement, contrast and text-size rules. A finding names the file, the
  node's path in the tree and the rule id, so a plugin error reads like any other:
  `ui/surfaces/title.ron: title.new-game ui.layout.outside: ...`. `<pack-dir>`'s Keiko cases are
  checked in the same run.

- **See it.** `--preview` draws every surface a take reaches through the pack's plugin, plus one
  `play-speaker-<key>.png` per `speakers` entry. A plugin error exits `1` while still writing the
  frames so you can inspect what went wrong. `--take` follows the same rule when a plugin fails. It
  judges the plugin once, prints one `plugin:` line with the findings and draws the reference look
  for every take.

- **What a player sees when it fails.** The whole plugin is dropped so every surface draws the
  reference look, never a mix. Launch shows the Notice `This pack's look failed to load. Showing the
  default look.` and writes the findings to `<pack-dir>.log`. The story still plays: a broken look
  never blocks a pack.

## Restyle the stage

A pack may ship a stage plugin: an optional `stage/` folder holding `stage.ron` and the PNG images
it names. It configures sprite positions, `auto` arrangement, per-NPC offsets and idle loops,
background fit and treatment and looks. It also defines speaker focus, sprite tracks, transitions,
`fx` effects and ambient loops. A pack without `stage/` draws the reference stage, and a stage
plugin with an error is dropped whole while the pack still plays. The format is in
[the stage plugin format](https://github.com/SairaDev02/unmei-vn/blob/v0.3.1/docs/stage-plugin-format.md)
and [its spec](https://github.com/SairaDev02/unmei-vn/blob/v0.3.1/docs/stage-plugin-spec.md).

## Translate the pack

A pack translates its interface and content with an optional `lang/` folder beside `pack.ron`, one
`lang/<tag>/` folder per language. This demo pack ships no `lang/` folder, so it stays in its source
language. Add the folder only to your own copy. The author reference is
[the language pack format](https://github.com/SairaDev02/unmei-vn/blob/v0.3.1/docs/language-pack-format.md).

- **Source language.** `pack.ron` takes an optional `language` tag and defaults to `en-US`. A
  language pack must use a canonical tag: `ll` (`ja`, `es`), `ll-RR` (`en-US`), `ll-Ssss`
  (`zh-Hans`) or `ll-Ssss-RR` (`zh-Hans-CN`).
- **`lang/<tag>/lang.ron`.** Required. It declares `format_version: 1` and the language's display
  `name`. Optional fields are `pack_name`, `tagline`, `speakers`, `values` and `copy`. `speakers`
  keys by NPC id, NPC name or raw speaker text (not `Narrator`). `values` maps string state values
  by state key, and `copy` overrides interface copy keys such as `play.deciding`.
- **`lang/<tag>/scenes/<scene_id>.ron`.** Optional per scene. Its `say` map keys by
  `("Speaker", "source text")` as written before interpolation. Its `choices` map keys by the
  authored option text.
- **Keep placeholders exact.** Every translated say-line and `copy` override must carry the same
  `{var}` placeholders as its source. A missing or extra placeholder is `lang.placeholder`. A
  missing or stale entry shows the source text instead of failing the pack.
- **Partial languages are marked.** A language with untranslated entries still appears in Settings
  as `Name · Partial (N%)`. A language folder with a parsing or validation error is dropped alone
  and logged. The other languages still load.
- **Check and preview.** `unmei-play <pack-dir> --check` validates every `lang/<tag>/` and lays out
  the source language and each valid translation. Expanded or CJK text that overflows a surface is
  reported. `unmei-play <pack-dir> --preview <dir> --lang <tag>` renders the chosen language with
  the embedded Noto fallback faces. An invalid, absent or failed tag exits `1`.
- **Play and Backlog.** A pack with a valid translation adds the Language row to the Play group in
  Settings. It cycles the source language and every valid `lang/<tag>/` in tag order. Switching
  language re-renders the dialogue, choices, menus, title and the whole Backlog without moving the
  runner or the read log. Save slots do not change.
- **Draft translations.** `author/profile.ron` may carry optional `translations.<tag>` guidance,
  glossary and lint rules for the authoring CLI. `unmei author translate <scene> --lang <tag>` drafts
  missing entries, `--meta` drafts the metadata and copy overrides, and `--status` reports what is
  missing or stale.

## Rules of thumb

- Scene, NPC and asset ids are filename stems. Renaming a file renames the id everywhere it is
  referenced.
- Every decision config needs a `fallback`, so the pack still plays when the Decisions call fails or
  no key is set.
- Declare every key used in a scene `set`, a condition, an NPC config's `state_keys` or a say-line
  interpolation in `state.ron`. Match the kind the script assigns.
- Prefer bucketed values (`"low"` / `"high"`) over raw counters in `state.ron`. Record the terms in
  `pack.glossary.md`.
