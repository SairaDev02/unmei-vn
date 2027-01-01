---
title: Test your pack with Keiko
summary: Write a case under tests/, run every case with one command, build one step at a time, then explore every path and keep each finding as a regression case.
keywords:
  - verification
  - content-pack
  - player-input
  - decisions
  - failure-posture
  - pack-validation
---
# Test your pack with Keiko

Keiko plays your pack the way a player does, in a window that never opens, and checks what that
player sees. This page takes you from an empty `tests/` folder to a case that runs with one command,
then through stepping and exploration. [`docs/keiko-spec.md`](../keiko-spec.md) owns the case format,
the commands and every rule on this page; when the two disagree, the spec is right.

## Before you start

- A pack folder. This page calls it `my-pack`, the copy of the demo pack that
  [`write-your-first-pack.md`](write-your-first-pack.md) makes.
- The player archive for your platform, extracted as in
  [`play-the-demo.md` § 2](play-the-demo.md#2-extract-it-into-its-own-folder). Keiko is a set of flags
  on `unmei-play`, and the archive ships the demo pack with a worked case at
  `demo-pack/tests/opening.keiko`. You need no Rust toolchain and no API key.
- A plain-text editor.

Where a command on this page shows `unmei-play`, type `.\unmei-play` in PowerShell or `./unmei-play`
in `sh`, in the folder that holds the executable. A Keiko mode opens no window, and it reads and
writes none of your save slots, settings, read log, session log or API key: every take runs on a throwaway
copy of the pack ([`docs/keiko-spec.md` § 4.2](../keiko-spec.md#42-the-sandbox-k17)). Automated
Windows and Linux checks test Keiko and the other headless modes. Desktop play on Linux is
unverified on desktop hardware
([`docs/release-certification.md` § Platform support](../release-certification.md#platform-support)).

## 1. Write a case

A case is one file in the pack's `tests/` folder, named `<id>.keiko`, where the file stem is the case
id and one file holds one case. The player ignores `tests/` during play, so the folder ships with the
pack and changes nothing about it. This is the opening of the demo pack's own case:

```text
keiko 1
# The demo's opening, played offline: the choice, the reunion decision's authored
# fallback, and the epilogue it lands.
decide ace.greet fallback
setting play.text_speed 0

new-game
expect surface play
expect scene first_meeting
expect speaker "Narrator"
expect revealed
advance
expect speaker "Ace"
expect line "You're not from around here, are you?"
```

- **Line 1 is the version line.** `keiko 1` is the only version. A missing or unknown version fails
  the case with `keiko.case.version`, and nothing else in the file is read.
- **Comments start with `#`.** A line whose first non-blank character is `#` is a comment, and blank
  lines are ignored.
- **Headers come before the first step.** A header sets one decision landing (`decide`), one settings
  value (`setting`), one starting file (`fixture`), one fault (`fault`), dev mode (`dev`), or a start
  at a scene instead of the title (`start`, with optional `state` overrides). A header after a step
  fails with `keiko.case.header-order`,
  [`docs/keiko-spec.md` § 2.2](../keiko-spec.md#22-header-lines) lists every header.
- **Steps follow, one per line.** Tokens are separated by spaces, and a quoted string uses `"`, with
  `\"` and `\\` as its only escapes. A case is checked against the pack before the player starts, so
  an unknown NPC, question, action, scene, state key, settings key or control id fails before boot.

## 2. Run your cases

1. Run every case in the pack. With no id, `--take` runs every case under `tests/`, saved findings
   included, in byte order of their relative paths. Pass an id after `--take`, such as `--take opening`,
   to run one case:

   ```powershell
   .\unmei-play my-pack --take
   ```

   ```sh
   ./unmei-play my-pack --take
   ```

2. Read each result and the exit code. A passing case prints `PASS <id>`, its last surface and the
   observation it finished on. A failing case prints `FAIL <id>`, a rule id, the line and the value
   it expected and the one it observed
   ([`docs/keiko-spec.md` § 10.2](../keiko-spec.md#102-rule-ids)). The three exit codes are the same
   for every Keiko mode ([`docs/keiko-spec.md` § 10.3](../keiko-spec.md#103-exit-codes)):

   | Code | Meaning |
   |---|---|
   | 0 | Every take passed. |
   | 1 | A take failed or a case was invalid. |
   | 2 | The command line was wrong, such as two modes in one command. |

   This is the demo pack's case, played offline, which exits `0`:

   ```console
   $ ./unmei-play demo-pack --take
   PASS opening (play)
   play · 0.000s · epilogue:17
     Narrator: "She is already walking away."  [revealed]
     staging: bg school_gate · ace=neutral · music music_evening
     state: affinity_level="low" letters_found=0 met_ace=true
     slots: autosave=ok:epilogue
   ```

### Options for `--take`

- Add `--format json` for a script or a report. Every mode then prints one JSON document to stdout.
  A take document holds one entry per case with its `result`, its `failure` or `null` and its
  `observation` ([`docs/keiko-spec.md` § 10.1](../keiko-spec.md#101-text-and-json)). The same case
  run twice gives byte-identical output.
- Add `--keep` when a failure depends on the throwaway copy a take ran on: the take folder is kept
  and its path is printed, so you can read the sandbox's sidecars.

## 3. The steps and assertions you write

Each step does one thing. These are the five kinds a case uses most:

| Kind | Steps |
|---|---|
| Player intent | `new-game`, `continue`, `advance [n]`, `pick <n>`, `pick "<text>"`, `menu`, `activate <control>`, `save <n>`, `load <n>`, `load autosave`, `auto`, `skip` |
| Raw input | `press <key>`, `hold <key>`, `release <key>`, `type "<text>"`, `paste "<text>"` |
| Clock | `wait <duration>`, a decimal number with `s` or `ms`, such as `wait 2s` |
| Fault control | `release-decision <npc>.<question>`, `release-key-check`, `unblock <target>` |
| Rendering | `frame [name]`, `click <control>`, `click <x> <y>` |

An intent reaches the player as real input messages, exactly as a key press would, so input ownership
and the held-key rules hold inside a take. `activate` names a control by its role id, such as
`title.new-game`, `overlay.slot.2` or `confirm.yes`, never by its displayed text. It walks to the
control by the shortest route of arrow and `Tab` presses, as a player would, then presses `Enter`.
A control no key reaches, such as the Settings back control, fails the step with
`keiko.step.no-target`, so a case uses `click` or `menu` there.
`save` and `load` open the overlay and activate the slot's row, and a confirmation that the row asks
for stays open. A load always asks, and so does a save over an occupied slot. Answer it with
`activate confirm.yes` or `activate confirm.no`:

```text
save 1
load 1
activate confirm.yes
expect surface play
```

Every take also checks the focus after each step: when the focus lands on a control the current
surface does not draw, the take fails with `keiko.focus.hidden` at that step.
[`docs/keiko-spec.md` § 3](../keiko-spec.md#3-steps-k9k12) lists every step with its exact input, and
[§ 3.2](../keiko-spec.md#32-control-ids-k10) lists every control id.

A case can also look at the screen and click it. `frame [name]` writes the current frame as a
1280×720 PNG beside the pack, under `<pack-dir>.keiko/frames/<case>/`, and prints the path. The
file stays after the run.
`click <control>` presses a control by its role id, at the point the control is drawn, and
`click <x> <y>` presses a point in the same 1280×720 frame. Both go through the player's own hit
test, so a control that another surface covers takes no click, exactly as for a player. Both need a
software rasterizer, WARP on Windows and Mesa's llvmpipe on Linux. A machine without one fails the
step with `keiko.render.unavailable` and still runs the steps before it
([`docs/keiko-spec.md` § 13](../keiko-spec.md#13-slice-2-frames-and-position-clicks-k14-k9)).
`expect control <id> rect <x> <y> <w> <h> [±<t>]` checks where a control is laid out in the same
frame: its top-left corner and its size, each within `t` pixels, `0.5` when you give none. It
compares positions and sizes only, never pixels, and needs the same rasterizer.

An assertion starts with `expect` and compares one part of what the player sees or stores: the
surface; the Monitor; the speaker, the full say-line, whether the reveal finished or the choice
options; the Notice; one control's condition or label; the staging of background, sprites and music;
auto and skip mode; a pending decision; the scene and label; the state map; the read log; a save slot;
or a failure line, one of the `error` and `warn` lines the player logs when something fails.
`expect no-log` asserts that a failure line did not appear. A log assertion reads only these lines
and not the session log, so `expect log info` never matches and `expect no-log info` always passes.
A failing assertion ends the take with `keiko.expect` and prints the expected and the observed value.
[`docs/keiko-spec.md` § 3.5](../keiko-spec.md#35-assertions-k11-k12) has the table of forms.

Text matching is exact and case-sensitive. Use `expect line contains "<text>"` and
`expect notice contains "<text>"` when a line holds a state value you also assert.

## 4. Decisions and the offline posture

A take never calls the model and needs no key. For each decision the case cares about, write a
`decide` header with one of the question's actions, or with `fallback`. A decision the case leaves
unset lands on the author's fallback and writes the same log line the player writes with no key, so a
case observes the offline posture a player gets ([`docs/keiko-spec.md` § 6](../keiko-spec.md#6-decisions-k15-k16)).
That fallback is never a finding.

`--take --live` sends the decisions a case leaves unset to NanoGPT. It needs `NANOGPT_API_KEY` in the
environment, and it marks each result live and nondeterministic, so a live take is evidence that a
model answered and not a regression test. Use it to check a prompt change, not in the suite you keep.

## 5. Fixtures and faults

A take starts with no save slots, no read log, no settings and no credential, so Continue is disabled
unless the case supplies one. `fixture <kind> <path>` copies a file from the pack's `tests/` folder
into the place the player reads before boot. The kinds are `slot-1`, `slot-2`, `slot-3`, `autosave`,
`legacy-save`, `read-log`, `settings`, `credential` and `env-key`
([`docs/keiko-spec.md` § 7.1](../keiko-spec.md#71-fixtures)). Only synthetic keys belong in a fixture,
and the key in an `env-key` fixture stands in for the environment variable.

`fault <name> [args]` declares a failure from a fixed list: an obstructed sidecar write, a missing or
undecodable asset, a deleted or replaced pack file, an unreadable credential file, a decision that
fails, is slow or is held, or a key check with a fixed verdict. The list is closed, and a fault
outside it fails the case before boot. A held decision or key check is released with the matching
fault-control step. [`docs/keiko-spec.md` § 7.2](../keiko-spec.md#72-the-fixed-fault-list) lists every
fault, its argument and the effect it has.

## 6. Build a case one step at a time

Two commands build a case without editing it by hand, and both replay it from the first line, so each
one lands where the last one stopped.

1. Print what the player sees. `--observe` replays a case and prints the observation. It never writes
   the case file, and a `frame` step in the case still writes its PNG
   ([`docs/keiko-spec.md` § 13](../keiko-spec.md#13-slice-2-frames-and-position-clicks-k14-k9)):

   ```powershell
   .\unmei-play my-pack --observe opening
   ```

   ```sh
   ./unmei-play my-pack --observe opening
   ```

2. Apply one step and keep it. `--step` replays the case, applies the step and appends it to the file
   only when it passed, then prints the observation
   ([`docs/keiko-spec.md` § 8](../keiko-spec.md#8-stepping-k21-k22)):

   ```powershell
   .\unmei-play my-pack --step opening 'expect notice none'
   ```

   ```sh
   ./unmei-play my-pack --step opening 'expect notice none'
   ```

   A step that fails leaves the file unchanged and exits 1, so a stepped case only holds steps that
   passed. A case id that names no file is created as `keiko 1` plus the step, and a header is
   accepted as a step only while the case has none.

The result is an ordinary case: `--take` runs it unchanged.

## 7. Explore every path

`--explore` walks the pack by itself. From New Game it takes every choice option and every landing
key of every decision point, depth first, replaying each branch as its own take. A park it already
reached is not expanded again.

```powershell
.\unmei-play my-pack --explore --budget 10000
```

```sh
./unmei-play my-pack --explore --budget 10000
```

- `--budget N` caps the steps applied, replays included. The default is 10000, and the same pack and
  budget always give the same result.
- `--from <id>` starts at the end of an existing case and inherits its headers.
- The text output lists each finding, then the coverage summary. This is the demo pack:

  ```console
  $ ./unmei-play demo-pack --explore
  reached 3 of 3 scenes
  budget: 94 of 10000
  ```

- A finding is a panic, a Notice, a defensive failure, a warning or error log row the pack causes, a
  park no input can leave, or a world that never settles. Taking a fallback is never a finding.
- Each finding is saved as `tests/findings/<rule>-<hash>.keiko`, holding that branch's headers and
  steps and a closing assertion that the problem does not occur. The saved case fails while the
  problem exists and passes once you fix it, so keep it as a regression case and run it with `--take`.
  A rerun of exploration adds nothing new ([`docs/keiko-spec.md` § 9.4](../keiko-spec.md#94-saved-findings-k26)).
- Coverage is information, never a failure. It names, per scene, the say-lines and choices reached
  and the scenes never entered, and a spent budget ends the walk with `budget spent`.
- `--explore` exits 1 when it saved at least one finding, so a script can gate on it.

`--explore --menus` walks the menus instead of the story. From the title it presses every arrow,
`Tab`, `Enter` and `Esc` from each focus on each menu surface, breadth first, within the same budget.
On the play surface it only presses `Esc`, so it reaches the pause menu without reading on.

- A menu finding is a panic, a world that never settles, a focus on a control the surface does not
  draw (`keiko.focus.hidden`), or a surface that four `Esc` presses cannot leave for the title or
  play (`keiko.unwind`).
- A `keiko.focus.hidden` finding is saved like any other, and the saved case fails at the step that
  hides the focus. A `keiko.unwind` finding is reported but not saved, because no assertion can
  express it.
- Coverage names, per surface, the controls the walk focused out of the controls listed.

## 8. Draw a line or a scene without a case

A preview draws the pack on the software rasterizer and writes each frame as a 1280×720 PNG, so you
can look at a line or a whole scene without playing to it. It opens no window, needs no key, and reads
and writes none of your save slots, settings, read log, session log or API key
([`docs/check-preview-spec.md` § 9](../check-preview-spec.md#9-the-preview-c4-c5-c7--slice-2)). Write the
frames to a folder outside the pack.

Prerequisite: a preview needs a software rasterizer, WARP on Windows and Mesa's llvmpipe on Linux. A
machine without one fails with `keiko.render.unavailable` before any frame, as the `frame` step does
([`docs/keiko-spec.md` § 13](../keiko-spec.md#13-slice-2-frames-and-position-clicks-k14-k9)).

1. Draw one line. `--at SCENE:LINE` writes `at-<scene>-<line>.png` at the park that line produces:

   ```powershell
   .\unmei-play my-pack --preview preview --at reunion:19
   ```

   ```sh
   ./unmei-play my-pack --preview preview --at reunion:19
   ```

   The line must be a say-line, a `choice` or a `decide`. Any other line, and a line the picks cannot
   reach, reports `keiko.case.reference` and writes nothing.

2. Draw a scene. `--scene` writes one PNG at every park the default picks meet, from the scene's first
   line until it leaves the scene:

   ```powershell
   .\unmei-play my-pack --preview preview --scene first_meeting
   ```

   ```sh
   ./unmei-play my-pack --preview preview --scene first_meeting
   ```

   The files are `preview/scene-first_meeting-7.png`, `preview/scene-first_meeting-10.png` and so on,
   one per park, including a `choice` and a `decide`.

3. Reach the path you mean. `--pick 2` takes the second option at the first choice and `--pick 2,1`
   takes the second and then the first. Any choice reached after the `--pick` list ends takes option
   `1`. A `--pick` value outside `1..=min(9, options)` for the choice it reaches fails with
   `keiko.case.reference` and writes no frame
   ([`docs/check-preview-spec.md` § 9.1 What it renders](../check-preview-spec.md#91-what-it-renders)).
   `--state FILE` merges a RON map over `state.ron`, so a line only one state reaches can be drawn:

   ```ron
   (affinity_level: "high",)
   ```

   ```powershell
   .\unmei-play my-pack --preview preview --at epilogue:10 --state high.ron
   ```

   ```sh
   ./unmei-play my-pack --preview preview --at epilogue:10 --state high.ron
   ```

4. Draw every surface. With no `--scene` and no `--at`, the preview renders the fixture states
   in [`docs/ui-plugin-spec.md` § 12](../ui-plugin-spec.md#12-preview-r23), each from a fresh take, as one
   PNG per state:

   ```powershell
   .\unmei-play my-pack --preview preview
   ```

   ```sh
   ./unmei-play my-pack --preview preview
   ```

   The files are `preview/title-fresh.png`, `preview/title-continue.png` and
   `preview/title-settings.png` for the title and its Settings door; `preview/say.png`,
   `preview/narration.png`, `preview/choice.png`, `preview/decision.png` and `preview/scene-end.png`
   for the play frame; one `preview/contents-<section>.png` per section of the contents page
   (`save`, `load`, `timeline`, `gallery`, `settings`); `preview/still.png` for the still a gallery
   card opens; `preview/legacy-picker.png` for the one-time import dialog; and one
   `preview/confirm-<kind>.png` for each confirmation dialog. A pack with a loaded stage plugin also
   writes `preview/stage-positions.png` and one `preview/stage-bg-<id>.png` per `backgrounds` entry
   ([`docs/stage-plugin-spec.md` § 12](../stage-plugin-spec.md#12-the-preview)). A state this pack cannot reach writes no
   file and is reported as a `preview.state.unreachable` warning naming the state. A pack that declares
   no scene order in `pack.ron` reports the Timeline's one confirm, and a pack whose legacy save
   (`<pack-dir>.save.ron` beside the pack) is missing, unreadable or names a scene it lacks reports the
   legacy picker.

5. Read the result. The folder is created when missing, and a folder inside the pack is a usage
   error. A rerun overwrites the files it names and leaves every other file in the folder alone. Exit
   `0` means every frame was written, or only `preview.state.unreachable` warnings occurred, `1` a
   finding or a pack that does not load, and `2` a usage error.

## Next

- [`write-your-first-pack.md`](write-your-first-pack.md): the pack this page tests.
- [`format-overview.md`](format-overview.md): where each file a case asserts on fits.
- [`docs/keiko-spec.md`](../keiko-spec.md): the case format, the steps and the fault list.

Guide home: [`README.md`](README.md), with the routes for players, authors and contributors.
