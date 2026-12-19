---
title: Keiko — build-ready spec
summary: The build-ready spec for Keiko, Unmei's end-to-end testing framework, covering commands, case format, takes, sandbox, faults, stepping and exploration.
keywords:
  - verification
  - content-pack
  - player-input
  - decisions
  - agent-tooling
  - ci
---
# Keiko — build-ready spec

**Status (2026-11-18).** Slices 1 and 2 are **built**, on the integration branch `spec/28-keiko`. A case may carry `frame` and `click`: both draw the player's own composition at 1280×720 on wgpu's fallback adapter ([`app/src/keiko/render.rs`](../app/src/keiko/render.rs)), and a machine without one fails them with `keiko.render.unavailable`. This page turns the accepted [Keiko requirements](keiko.md) (K1–K31) into a build-ready spec. The decisions §10 of the requirements left open were settled with the maintainer on 2026-11-17 and are recorded where they apply. Each section names the requirement it implements. When this page and the requirements disagree, the requirements win and this page is wrong.

**Slice 3 (specified 2026-11-27, issue #179).** Slice 3 is built on the branch `claude/keiko-improvements-d652c3`. It adds planned routes for `activate` (§3.1), layout assertions (§3.5, §13), the always-on focus check (§4.3), the menu walk (§9.5) and fixture packs for menu states the demo pack cannot reach (§14).

**Slices.** The build ships in three slices. Each slice is complete and mergeable on its own.

| Slice | Contents | Done when |
|---|---|---|
| 1 | Commands (§1), cases (§2–§3), takes (§4), observations (§5), decisions (§6), fixtures and faults (§7), stepping (§8), exploration (§9), output (§10), check and packaging (§11), the shared replay (§12), the gate and the docs (§14). | §15's slice-1 rules pass, and the [requirements' Done when](keiko.md#done-when-for-the-build) holds. |
| 2 | Frames and position clicks on the software rasterizer (§13). | §15's slice-2 rules pass. |
| 3 | Fixture packs E and the new G and L cases (§14), planned routes (§3.1, §3.2), the menu walk (§9.5), the always-on focus check (§4.3) and layout assertions (§3.5, §13), built in that order. | §15's slice-3 rules pass. |

The smoke-checklist migration needs no GPU, so slice 1 meets the requirements' Done when without slice 2.

---

## 1. Commands (K3, K27)

Keiko is hosted by `unmei-play` as flags on the pack. The launch grammar in [`app/src/launch/mod.rs`](../app/src/launch/mod.rs) gains these:

```text
unmei-play [PACK_DIR] --take [ID...] [--live] [--keep] [--format text|json]
unmei-play [PACK_DIR] --step ID STEP [--keep] [--format text|json]
unmei-play [PACK_DIR] --observe ID [--keep] [--format text|json]
unmei-play [PACK_DIR] --explore [--menus] [--budget N] [--from ID] [--keep] [--format text|json]
```

- **One Keiko mode per invocation.** `--take`, `--step`, `--observe` and `--explore` are mutually exclusive. When the plugin family's `--check` and `--preview` are built, they join the same exclusive group.
- **Mode modifiers.** `--live` is valid only with `--take`. `--menus`, `--budget` and `--from` are valid only with `--explore`. `--menus` selects the menu walk (§9.5) in place of the story walk (§9.1). *(Amended 2026-11-27.)* `--keep` and `--format` are valid with every mode. `--dev` is a usage error alongside a Keiko mode, because a case sets dev mode itself (§2.2).
- **Values.** `ID` is a case id: the file stem of `tests/<id>.keiko`, matching `[a-z0-9][a-z0-9_-]*` or `findings/<stem>` (§9.4). `STEP` is one step line (§3), passed as one argument. `--take` with no `ID` runs every case under `tests/`, `tests/findings/` included, in byte order of their relative paths.
- **PACK_DIR.** It resolves exactly as for play ([`resolve_pack`](../app/src/launch/pack.rs)), so the demo pack beside the executable is the default.
- **Usage errors** exit 2 before any startup work, as today.
- **No window.** A Keiko mode never creates a window, never opens the pack's real session log and never reads the user's settings, saves, read log or credential file (K17).
- **Help.** `--help` lists the Keiko flags in a "Testing (Keiko)" group.

Exit codes are listed in §10.3.

## 2. The case file (K6–K8)

A case is `tests/<id>.keiko` in the pack folder, UTF-8, one item per line, with LF or CRLF line endings. The engine's pack loader already reads only the files it knows, so the player ignores `tests/` during play (K6). [§16](#16-amendments) adds the folder to the pack layout.

### 2.1 Shape

```text
keiko 1
# Offline: Ace answers coldly after silence
decide ace.greet cold
setting play.text_speed 0

new-game
advance 2
pick "Stay silent"
expect speaker "Ace"
expect line contains "Fine, don't talk"
expect state affinity_level = "low"
```

- **Line 1 is the version line**, `keiko <n>`. Version 1 is the only version. A missing or unknown version fails the case with `keiko.case.version` and nothing else in the file is parsed (K8).
- **Comments** start with `#` as the first non-blank character. Blank lines are ignored. There are no trailing comments.
- **Header lines** (§2.2) come before the first step. A header line after a step is `keiko.case.header-order`.
- **Steps** (§3) follow, one per line.
- **Tokens** are separated by spaces. A quoted string uses `"`, with `\"` and `\\` as its only escapes. Text matching is exact and case-sensitive after both sides are NFC-normalised.
- **Additive changes keep version 1** (K8): a new step, header, fault or observation field. Removing or changing the meaning of any of them bumps the version.

### 2.2 Header lines

| Header | Meaning | Ref. |
|---|---|---|
| `decide <npc>.<question> <action>` | Sets the landing key of one decision point. `<action>` is one of the question's actions or `fallback`. | K15 |
| `setting <key> <value>` | Writes one value into the sandbox settings file before boot. Keys are the settings file's own (`audio.master`, `audio.music`, `audio.sfx`, `audio.muted`, `audio.voice_blips`, `play.text_speed`, `play.auto`, `play.fullscreen`, `play.reduce_motion`), plus `language` across the pack's language choice, with values in the file's RON form. The player's own validation applies, so an out-of-range value normalises as it would in play. *(Amended 2026-11-18: `audio.muted`, not `audio.mute`, which is the settings file's field name; 2026-12-19: `audio.voice_blips` and `play.reduce_motion` join the key list; 2026-12-19, language packs slice 3 (#365): `language <tag>` boots in the requested language.)* | K18 |
| `fixture <kind> <path>` | Copies a file from the pack's `tests/` folder into the sandbox before boot (§7.1). | K18 |
| `fault <name> [args]` | Declares a fault from the fixed list (§7.2). | K19 |
| `dev` | Starts the player in dev mode. Without it, dev mode is off in every build, so a case behaves the same in a debug and a release binary. | K20 |
| `start <scene-id>` | Starts play at the top of a scene instead of at the title (§12). | K29 |
| `state <key> = <value>` | With `start` only: overrides one initial state value. The value is in `state.ron`'s form. | K29 |

**Static validation.** A header that names an unknown NPC, question, action, settings key, scene or state key fails the case before boot, with the rule ids of §10.2. So does a fixture path that does not exist, or a fault outside the list.

## 3. Steps (K9–K12)

A step is an **intent**, a **raw input**, a **clock move**, an **assertion** or (slice 2) a **frame** request. Intents and raw inputs reach the player only as real input messages written into the world: `ButtonInput` presses and releases, `KeyboardInput` messages for text entry, and the in-memory clipboard port for paste. No step changes runner, menu or save state directly (K9). Every input step is followed by the settle rule (§4.3).

### 3.1 Intents

| Step | Input it produces |
|---|---|
| `new-game` | Activates `title.new-game` (below). |
| `continue` | Activates `title.continue`. |
| `advance [n]` | Presses `Space` `n` times (default 1), settling after each. A line still revealing takes one press to finish revealing, exactly as for a player. `n` is at most 1000. A larger `n` is a `keiko.case.syntax` finding at parse time. *(Amended 2026-11-27: the limit.)* |
| `pick <n>` / `pick "<text>"` | Presses `Digit<n>` for the option with that 1-based index, or with that exact source text. A text that matches no option, or more than one, fails the step with `keiko.step.no-target`. |
| `menu` | Presses `Escape` (opens the overlay, or backs out of the current view). |
| `activate <control>` | Moves focus to the control along its planned route (below), then presses `Enter`. It fails with `keiko.step.no-target` if the control is not on the current surface or no route reaches it, and with `keiko.step.disabled` if it is disabled. *(Amended 2026-11-27: a planned route, not the arrows tried in a fixed order.)* |
| `save <1-3>` | `menu` if the overlay is closed, then activates `overlay.save-tab` and `overlay.slot.<n>`. A confirm that appears is left open for the case to answer. |
| `load <1-3\|autosave>` | The same with `overlay.load-tab`. |
| `auto` | Presses `KeyA`. |
| `skip` | Presses `Tab` (seen skip). |

**Planned routes (added 2026-11-27).** `activate` plans its route before it presses a key:

- **One walk function.** The menu module gains one pure function that maps a surface's walk context, a focus and a key to the focus that key moves to, or to no move. The context covers the view, the confirm, the legacy picker, the door, the Gallery's columns and the entry counts. The player's own menu input calls the same function for every focus move, so the plan and the player cannot disagree. The function holds no world access and changes no state. Moves that change something besides focus, such as a slider step or a still browse, are not focus moves and are never planned.
- **The walk keys** are `ArrowDown`, `ArrowRight`, `ArrowUp`, `ArrowLeft` and `Tab`, in that order.
- **The search.** Keiko searches breadth first from the current focus over the walk keys and takes the shortest key sequence to the target. Between two routes of the same length, it takes the one whose first differing key comes first in the order above. The search ends when no new focus is reachable.
- **The presses.** Keiko presses each key of the route as real input, settling after each (K9, §4.3). After each press, the focus must be the route's next stop. If it is not, the step fails with `keiko.step.no-target` and names the key and the focus the player reached.
- **No route.** When the search exhausts without reaching the target, the step fails with `keiko.step.no-target`, naming the starting focus and the number of stops searched. Nothing is pressed.
- **No fallback.** There is no fixed key order and no `Tab` fallback. `Tab` is planned only where the surface's walk uses it.

### 3.2 Control ids (K10)

A control is named by a stable role id, never by its displayed text. This table is the one owner of these ids. The UI plugin's control names and copy keys reuse them ([§16](#16-amendments)).

| Surface | Ids |
|---|---|
| Title | `title.continue`, `title.new-game`, `title.settings`, `title.gallery`, `title.quit` |
| Play | `play.save`, `play.load`, `play.auto`, `play.skip`, `play.log`, `play.menu`; `play.choice.<n>` (1-based, in option order, while a choice is up) |
| Overlay | `overlay.save-tab`, `overlay.load-tab`, `contents.section.backlog`, `overlay.slot.1`, `overlay.slot.2`, `overlay.slot.3`, `overlay.slot.autosave`, `overlay.resume`, `overlay.exit-to-title`, `overlay.settings`, `overlay.gallery`, `overlay.timeline`, `overlay.legacy` |
| Legacy picker | `legacy.target.1`, `legacy.target.2`, `legacy.target.3`, `legacy.cancel` |
| Settings | `settings.master`, `settings.music`, `settings.sfx`, `settings.mute`, `settings.voice-blips`, `settings.reset-audio`, `settings.text-speed`, `settings.language`, `settings.auto`, `settings.fullscreen`, `settings.reduce-motion`, `settings.reset-play`, `settings.key`, `settings.copy-path`, `settings.clear-key`; `settings.back` only from the title's door |
| Gallery | `gallery.card.<n>` (1-based, in entry order) |
| Timeline | `timeline.card.<n>` (1-based, in declared order) |
| Confirm | `confirm.yes`, `confirm.no` |

Each id maps to one `MenuFocus` value in [`app/src/menu/state.rs`](../app/src/menu/state.rs). The map is `focus_ids` in [`app/src/keiko/controls/ids.rs`](../app/src/keiko/controls/ids.rs), with a test that every `MenuFocus` variant has exactly one id. A control added later gets an id in the same change (additive, §2.1). The play frame's six quick-row controls are clicked rather than walked, so each has an id and a focus value while none joins a walk. A choice's options are walked by `↑`/`↓` and take focus, so `play.choice.<n>` names them in option order and the play surface's control list carries them while a choice is up. *(Amended 2026-11-24, with #114; 2026-12-05, with the option focus; 2026-12-17: `settings.voice-blips` joins the Settings id list, per [UI sounds and speaker style spec §7](ui-sounds-speaker-style-spec.md#7-the-voice-blips-setting); 2026-12-19: `settings.reduce-motion` joins it, per [stage plugin spec §10](stage-plugin-spec.md#10-never-blocking-skip-and-reduce-motion-s5s7); 2026-12-19: `settings.language` joins it, per [language pack spec §6](language-pack-spec.md#6-settings-file-and-settings-ui-l4); 2026-12-19: `play.log` joins the quick-row ids, per [language pack spec §5](language-pack-spec.md#5-live-lookup-saves-and-backlog-l8-g5).)*

**The control list (added 2026-11-27).** Each surface has a **control list**: the controls it draws that its walk can focus, plus its pointer-only controls, in walk order. The observation's `controls` field (§5.1), `activate`, the focus check (§4.3) and the menu walk (§9.5) all read this one list.

- **The overlay's sub-views.** The Settings, Gallery and Timeline views opened from the overlay's door draw the overlay's top bar narrowed to Save and Load. Their lists therefore begin with `overlay.save-tab` and `overlay.load-tab`. The same views opened from the title's door draw no top bar, and their lists do not hold these ids.
- **Pointer-only controls.** The play frame's six quick-row ids, `settings.back` and `legacy.cancel` are drawn, but no walk key focuses them. A player reaches them by a click or leaves with `Esc`. They stay on their surfaces' lists. `activate` on one fails with `keiko.step.no-target` (§3.1), so a case uses `click` or `menu` instead. `settings.back` is the title's door's control: the contents page moved its way out to its own left column, so the Settings section the page draws has no back control, its list omits the id, and a case asserting one there reads it absent. *(Amended 2026-11-26; amended 2026-12-19, with the Backlog build: the quick row has six ids, `play.log` included.)*
- **The page's foot.** The Gallery and the Timeline lists end with `overlay.resume` and, when the page draws it, `overlay.exit-to-title`, because their walks continue onto the contents page's foot. A view with no cards lists the foot too, since its walk reaches it on any arrow. *(Amended 2026-11-26, with #117.)*
- **Empty lists.** The still, the error screen, an empty Gallery and an empty Timeline list no control other than that foot.

### 3.3 Raw input

| Step | Input |
|---|---|
| `press <key>` | Press in one frame, release in the next. |
| `hold <key>` / `release <key>` | A press or release that stays until the matching step. A key still held when a take ends is released. |
| `type "<text>"` | One `KeyboardInput` message per character, into whatever owns text entry. |
| `paste "<text>"` | Fills the in-memory clipboard port, then presses `Ctrl+V`. The system clipboard is never touched. |

`<key>` is one of a fixed table of names, `KEY_NAMES` in [`app/src/keiko/steps.rs`](../app/src/keiko/steps.rs): `Enter`, `Space`, `Escape`, `Tab`, `Backspace`, `Delete`, `Home`, `End`, `PageUp`, `PageDown`, `ArrowUp`, `ArrowDown`, `ArrowLeft`, `ArrowRight`, `ControlLeft`, `ControlRight`, `ShiftLeft`, `ShiftRight`, `AltLeft`, `KeyA`, `KeyC`, `KeyF`, `KeyN`, `KeyR`, `KeyV`, `KeyX`, `F3`, `F5`, `F9`, `F11` and `Digit1` to `Digit9`. Any other name, including other Bevy `KeyCode` variants such as `KeyB`, `Digit0` and `F1`, fails with `keiko.case.syntax`.

### 3.4 The clock and fault steps (K4, K19)

| Step | Effect |
|---|---|
| `wait <duration>` | Advances the virtual clock by whole frames of exactly 1/60 s, rounding up. `<duration>` is a decimal number followed by `s` or `ms`. |
| `release-decision <npc>.<question>` | Releases a decision held by the `decision-hold` fault (§7.2). |
| `release-key-check` | Answers a key check held by `key-check hold` (§7.2). |
| `unblock <target>` | Removes a `write-blocked` obstruction (§7.2). |

A fault step for a fault the case did not declare fails with `keiko.case.reference`.

**Limits (added 2026-11-27).** A duration is malformed, and a case with one fails with `keiko.case.syntax` on its line, when it is too large for the runtime's `Duration`, so no value panics the parser. `wait` and the `decision-slow` fault (§7.2) take at most 60 s, the same as the live-answer limit (§6). A longer one is also a `keiko.case.syntax` finding at parse time, so `--check` catches it before any take runs. `wait 60s` parses.

### 3.5 Assertions (K11, K12)

An assertion compares against the current observation (§5). A failing assertion ends the take as failed with `keiko.expect`, and reports the expected value and the observed value. For `expect log` and `expect no-log` the observed value is the log line that answered the assertion, or the nearest one when none matched, rather than the park the take stopped at, which says nothing about what the log holds. *(Amended 2026-11-18.)*

| Step | Passes when |
|---|---|
| `expect surface <name>` | The current surface is `title`, `play`, `menu`, `settings`, `gallery`, `still`, `timeline`, `confirm` or `error`. |
| `expect monitor open\|closed` | The dev Monitor is open or closed. |
| `expect speaker "<text>"\|none` | The name tab shows exactly this text, or nothing. |
| `expect line "<text>"` / `expect line contains "<text>"` | The full say-line (not just the revealed part) is, or contains, the text. |
| `expect revealed` / `expect revealing` | The say-line has finished revealing, or has not. |
| `expect choices "<a>" "<b>" ...` | The options on screen are exactly these, in order. |
| `expect notice "<text>"` / `expect notice contains "<text>"` / `expect notice none` | The Notice shows this text, contains it, or is not shown. |
| `expect control <id> enabled\|disabled\|focused\|absent` | The control is in that condition on the current surface. |
| `expect control <id> label "<text>"` | The control shows exactly this label. |
| `expect control <id> rect <x> <y> <w> <h> [±<t>]` | The control's laid-out node has its top-left corner at (`x`, `y`) and the size `w`×`h`, each within `t` reference pixels. `t` defaults to `0.5`. The node is the one `click` targets (§13), at the 1280×720 reference size. A control with no visible node fails, and the observed value is `absent`. Before it measures, the step scrolls the control's nearest scroll container until the node is in view (§13). This step makes the take draw (§13). *(Added 2026-11-27. Amended 2026-11-28: the reveal.)* |
| `expect bg <id>\|none`, `expect music <id>\|none` | The staging matches. |
| `expect sprite <npc> <pose> [at <position>]\|none` | The staging matches, and `at <position>` also requires the sprite to be placed at that named position. `none` takes no `at`. *(Amended 2026-12-19, with [stage plugin spec §14](stage-plugin-spec.md#14-fixtures-keiko-the-showcase-and-the-docs).)* |
| `expect auto on\|off`, `expect skip seen\|force\|off` | The player's auto or skip mode matches. |
| `expect decision pending\|held\|none` | A decision is waiting for its answer, has an answer held by the paused overlay, or neither. |
| `expect scene <id>`, `expect label <name>\|none` | The runner is in this scene, after this label. |
| `expect state <key> = <value>` | The state map holds this value. |
| `expect read <scene>:<line>` / `expect unread <scene>:<line>` | The read log does or does not hold this line. `<line>` is the 1-based source line of the say-line in its `.unmei` file. |
| `expect slot <1-3\|autosave> empty\|unreadable\|scene <id>` | The slot's status matches. |
| `expect log <level> [row <n>] contains "<text>"` | Since the take began, the take's failure lines hold a line at this level (`error`, `warn`, `info`), optionally from failure row `<n>` of the [failure inventory](runtime-hardening.md#runtime-failure-posture), containing the text. The failure lines are the ones the take's own player logs under `unmei::failure`, not the session log or the sandbox's `<pack>.log`. Every failure row logs at `error` or `warn`, so `info` is accepted but never matches. *(Amended 2026-11-19: the take's failure lines, not the session log, and `info` never matches.)* |
| `expect no-log <level> [row <n>]` | No such failure line since the take began. `expect no-log info` therefore always passes. *(Amended 2026-11-19.)* |

## 4. The take (K2, K4, K17)

A **take** executes one case from its first line to its last, in its own sandbox, in the same process.

### 4.1 The Keiko composition

[`app/src/composition.rs`](../app/src/composition.rs) gains `keiko_app`, a third constructor beside `shipping_app` and `schedule_app`. It uses `schedule_app`'s headless selection, so there is no window, renderer or winit, and adds:

- `TimeUpdateStrategy::ManualDuration`, set by the take before every frame (§4.3).
- `RuntimeConfig` pointing at the sandbox pack, with dev mode from the case and a resolver from §6.
- `ClipboardPort::Memory`, and a `KeyCheckChannel` that follows the `key-check` fault (§7.2), or always answers `Unreachable` when no fault is declared. No take ever reaches the network unless `--live` is given.
- A session log opened on the sandbox's `<pack>.log`. It holds the version header only, because a take installs no global log subscriber. Log assertions read the take app's own funnel recorder, which holds the same `unmei::failure` lines the player writes to its session log. *(Amended 2026-11-19: the take's `<pack>.log` never carried the player's lines.)*
- The Keiko asset reader (§4.2) as the default asset source.
- No audio device. Music and sound effects are observed through staging only.

`UnmeiPlugin` is added unchanged. The shipping player gains no fault hook (K19): every fault in §7.2 acts through the sandbox, the asset source, the resolver or the key check.

### 4.2 The sandbox (K17)

*Decided 2026-11-17: copy the text files, read the assets in place.*

- **Where.** A fresh root per invocation, `<os-temp>/unmei-keiko-<pid>-<nonce>/`, and inside it one folder per take, `take-<n>/`.
- **The sandbox pack.** `take-<n>/<pack-name>/` holds a copy of every file in the pack folder except `assets/`, `tests/` and any `.git/` folder. Each copied file follows the pack file rule of [content format §2](content-format.md#2-pack-layout): a symlink, a non-regular file or a file over 16 MiB fails the take before boot *(amended 2026-11-28)*. Sidecars therefore land in `take-<n>/`, beside the sandbox pack, by the normal [sidecar rule](../engine/src/sidecar.rs). **The one-time legacy save** (`<pack-name>.save.ron`) is copied beside the sandbox pack when it sits beside the original one and passes the same pack file rule; one that does not is left behind rather than failing the take, because the player hides an unusable legacy save *(added 2026-12-01)*: it is the pack's own data, so the Save page offers its import entry in a take exactly as it does for a player, and an import inside a take renames the copy rather than the original.
- **Assets.** `RuntimeConfig` gains an `asset_root`, defaulting to `<pack_root>/assets`. `shipping_app`, `schedule_app` and the pack loader's asset checks in [`app/src/core/pack.rs`](../app/src/core/pack.rs) read it instead of joining `assets` themselves. A take sets it to the original pack's `assets/` folder, read-only. The Keiko asset reader wraps Bevy's file reader and applies the asset faults. It is installed only by `keiko_app`.
- **Credentials.** `take-<n>/config/` is the config dir passed to `credentials::resolve_launch`. `NANOGPT_API_KEY` and the endpoint override are never read, except by `--live` (§6).
- **Cleanup.** The take folder is deleted when the take ends, unless `--keep` is given, in which case its path is printed. The root is deleted at exit if it is empty.

### 4.3 Frames and settling (K4)

- **Frame step.** A frame that moves the clock moves it by exactly 1/60 s. Only `wait` moves the clock.
- **The settle rule.** After boot and after every input step, the take runs zero-duration frames until the world is **quiet**: no decision task in flight (unless a hold or slow fault holds it), no key check in flight (unless a `key-check hold` keeps it, until `release-key-check` runs), every asset handle the presentation watches has loaded or failed, and two consecutive frames leave the observation unchanged. A press needs one frame for its release, which settling covers.
- **Boot.** A take first settles on the title, or for a `start` case at the first park (§12).
- **Not settling.** If 600 frames pass without becoming quiet, the take ends as failed with `keiko.unsettled`. While a pending asset load or key check is the only thing keeping the world from quiet, settling spends no frames and waits in real time for up to 120 s, then ends with `keiko.unsettled`. *(Amended 2026-11-29: each wait's limit is counted from when that wait begins, not from the start of settling, so time spent before it and earlier waits in the same settle do not use it up.)*
- **The focus check (added 2026-11-27).** After boot and after every step, once the world has settled, the take checks the menu's focus. The take fails with `keiko.focus.hidden` when the surface's control list (§3.2) is not empty and the focus names no control on that list. The finding names the focus and the surface. A surface with an empty list is not checked. On an empty Gallery or Timeline the player has no card focus, whatever card its focus value holds ([Timeline](title-and-menu.md#timeline)), so a card focus there counts as no focus and passes. *(Amended 2026-11-27, in the build: the overlay's empty Timeline lists Save and Load, so its list is not empty.)* The check runs in every take and every mode, so a case never asks for it.
- **The focus must be in view (added 2026-11-30, issue #263).** In a take that draws (§13), the focus check also fails with `keiko.focus.hidden` when the focused control's laid-out node is not wholly inside its nearest scroll container's visible box, or not wholly inside the 1280×720 screen, within 1 reference pixel. A partly clipped control counts as hidden. A control in no scroll container is checked against the screen alone. The finding names the control, says whether it lies outside its scroll viewport or outside the screen, and gives the rect it measured. The check reads the node as the player's own systems left it. After a step whose reveal (§13) scrolled the view, this half is skipped until the focus moves, because that view is Keiko's, not the player's. The player lets the mouse wheel leave the focus out of view ([title-and-menu §5](title-and-menu.md#5-settings-from-the-title)), so a future wheel step would skip this half in the same way. A take that does not draw lays nothing out and is not checked for visibility. Whether every take can be checked waits for issue #119's answer on running UI layout without the renderer.
- **Panics.** Each take runs under `catch_unwind`. A panic ends the take as failed with `keiko.panic` and its message, and the next take builds a fresh app.
- **The end.** A take passes when every step applied and every assertion passed.

## 5. The observation (K11–K13)

After each step the take builds an **observation** from the world. Building it reads app resources and the presentation's text nodes. It never exposes entities, components or system order (K13).

### 5.1 Fields

| Field | Content |
|---|---|
| `surface` | The §3.5 surface name. |
| `monitor` | `true` when the dev Monitor is open. |
| `clock` | Virtual time since boot, in milliseconds. |
| `scene`, `label`, `line` | The runner's scene id, the nearest preceding label (or `null`), and the 1-based source line of the current park (or `null`). |
| `speaker`, `text`, `revealed` | The name tab text, the full say-line, and whether the reveal has finished. |
| `choices` | `[{ "index": 1, "text": "..." }]`. |
| `notice` | The Notice text, or `null`. |
| `controls` | On menu surfaces: `[{ "id", "label", "enabled", "focused" }]`, the surface's control list (§3.2) in walk order. |
| `staging` | `{ "background", "sprites": { npc: pose }, "music" }`. |
| `auto`, `skip` | `true`/`false`, and `"seen"`, `"force"` or `"off"`. |
| `decision` | `null`, or `{ "question": "ace.greet", "status": "pending" \| "held" }`. |
| `error` | On the error screen: its messages, in order. |
| `state` | The state map. |
| `slots` | `[{ "slot": "1", "status": "empty" \| "unreadable" \| "ok", "scene" }]`. |
| `live` | `true` once the take has called the real model (`--take --live`), otherwise `false`. |
| `log` | The take's failure lines (§3.5) written since the previous observation: `[{ "level", "row", "text" }]`. Each is an `error` or `warn` line under `unmei::failure`, never a session log line. *(Amended 2026-11-19: not the session log.)* |

The read log is not printed in full. It is asserted with `expect read` and `expect unread`.

### 5.2 Text form

The text form prints the same fields, one group per line, omitting empty ones:

```text
play · 4.250s · first_meeting:14 (after converge)
Ace: "You're not from around here, are you?"  [revealed]
  1 "Ask about the letter"
  2 "Stay silent"
staging: bg school_gate · ace=neutral · music music_morning
state: affinity_level="low" letters_found=0 met_ace=true
```

## 6. Decisions (K15, K16)

*Decided 2026-11-17: in live mode, a landing set by the case wins.*

- **Offline (every take without `--live`).** The take installs a Keiko resolver through the [resolver seam](adr/0009-decision-resolver-seam.md). For a decision the case sets with `decide`, it answers with that landing key. For any other decision, it lands on the author's fallback and writes exactly the log line the player writes with no key (failure row 10), so a case observes the offline posture unchanged. No key and no network are needed.
- **Live (`--take --live`).** Decisions the case sets still use their landing. Every other decision goes to NanoGPT through the real `DecisionsClient`, with the key from `NANOGPT_API_KEY` only, never the credential file (K17). With no key in the environment, `--live` is a usage error. While a live answer is pending, the clock does not move and settling waits in real time, up to 60 s. *(Amended 2026-11-29: counted from when that wait begins.)* The take's result is marked `live` and nondeterministic in text and JSON.
- **Faults** on decisions are in §7.2.

## 7. Fixtures and faults (K18, K19)

### 7.1 Fixtures

`fixture <kind> <path>` copies `tests/<path>` into the sandbox before boot. A fixture path, and the path of a `pack-file` or `pack-file-missing` fault, must be relative and stay inside its folder: a `..`, a root or a drive prefix is a `keiko.case.reference` finding, and a fixture must be a regular file under the 16 MiB pack file limit *(amended 2026-11-28)*. Without a fixture, a take starts with no sidecars and no credential (K18).

| Kind | Destination |
|---|---|
| `slot-1`, `slot-2`, `slot-3`, `autosave` | That save slot's sidecar path. |
| `legacy-save` | The legacy single-save path. |
| `read-log` | The read-log sidecar. |
| `settings` | The settings sidecar. `setting` headers are applied on top of it. |
| `credential` | `config/unmei/credentials`. Only synthetic keys belong in a fixture. |
| `env-key` | The file's first line becomes the take's environment-key override, as `NANOGPT_API_KEY` would. |

### 7.2 The fixed fault list

| Fault | Acts through | Effect |
|---|---|---|
| `write-blocked <target>` | Sandbox | Creates a directory at the target's temp path, so its atomic write fails. Targets: `slot-1`–`slot-3`, `autosave`, `read-log`, `settings`, `credential`. The `unblock` step (§3.4) removes it. |
| `asset-missing <path>` | Asset reader | Reading `assets/<path>` returns not-found. |
| `asset-corrupt <path>` | Asset reader | Reading `assets/<path>` returns bytes that cannot be decoded. |
| `pack-file-missing <path>` | Sandbox | Deletes the file from the sandbox pack. |
| `pack-file <path> <fixture>` | Sandbox | Replaces a sandbox pack file with `tests/<fixture>`, for a broken pack. |
| `credential-unreadable` | Sandbox | Makes the credential path unreadable (a directory where the file should be). |
| `decision-error <npc>.<question> transport\|answer\|refusal` | Resolver | The decision fails in that way and lands on its fallback with the matching diagnostic. |
| `decision-slow <npc>.<question> <duration>` | Resolver | The answer arrives once the virtual clock has moved by `<duration>` after the request. |
| `decision-hold <npc>.<question>` | Resolver | The answer is held until a `release-decision` step. |
| `key-check accepted\|rejected\|unreachable\|hold` | Key check | Every key check answers this way. `hold` answers only when a `release-key-check` step runs. |

The list is closed. A new fault is an additive change to this table (§2.1).

## 8. Stepping (K21, K22)

- **`--step ID STEP`** replays `tests/<ID>.keiko` from the start, applies `STEP`, and on success appends `STEP` to the file and prints the observation. If the file does not exist, it is created as `keiko 1` plus the step.
- **A header line as `STEP`** is accepted only while the case has no steps. Otherwise it is `keiko.case.header-order` and nothing is written.
- **Failure.** If the replay fails, or `STEP` fails (an assertion, a missing target), the file is left unchanged, the failure and the last observation are printed, and the exit code is 1. A stepped file therefore only ever holds steps that passed.
- **`--observe ID`** replays and prints the observation without changing the file.
- **Appending** keeps the file's existing line endings and adds a final newline.

Because takes are deterministic (§4.3, §6), each command lands exactly where the previous one left off. The stepped file is an ordinary case (K22).

## 9. Exploration (K23–K26)

*Decided 2026-11-17: the budget counts steps applied.*

### 9.1 The walk

- **Start.** A fresh take of the pack at `new-game`, or the end of case `--from ID`, inheriting its headers. Exploration adds `setting play.text_speed 0` (instant text) unless the case sets the text speed.
- **Moves.** At a say park, `advance`. At a choice, each option in index order, options 1–9 only, because a take presses a digit key to pick. *(Amended 2026-11-29: the 1–9 cap, decided with issue #191.)* At a decision point, each landing key in ascending byte order, then `fallback`, each as a `decide` header on that branch. Breadth first. *(Amended 2026-11-17: sorted, not declared, order. The engine holds a question's criteria in an unordered map, so declared order does not survive loading, and a sort keeps exploration deterministic.)*
- **Visited.** A park whose (scene, line, state map) was already reached is not expanded again (K23).
- **Replay.** Each branch is a fresh take replaying its own step list from the start, so findings reproduce from a plain case.
- **Budget.** `--budget N` caps the steps applied, replays included, across the whole walk. The default is 10,000. When the budget is spent, exploration stops and reports `budget spent` in the coverage summary. The same pack and budget always give the same result.

### 9.2 Findings (K24)

| Rule id | Finding |
|---|---|
| `keiko.panic` | A panic. |
| `keiko.notice` | A Notice was shown. |
| `keiko.defensive` | A defensive failure (failure posture `Defensive`). |
| `keiko.log.row-<n>` | A `warn` or `error` line from a failure row the pack causes: pack warnings, missing or undecodable assets, a missing decide point or decision label. |
| `keiko.stuck` | A park that is not the pack's end, where every move lands on a park already reached, which includes a move that goes nowhere. A park is the key `scene\|line\|state`, so the wait is not part of it. A hub whose every option returns to an already reached park is therefore reported. |
| `keiko.unsettled` | The settle rule did not reach quiet. |
| `keiko.focus.hidden` | The focus check failed (§4.3). *(Added 2026-11-27.)* |

Taking a fallback is never a finding (K24). Exploration offline never calls the model, so no transport or answer finding can occur.

### 9.3 Coverage (K25)

The summary lists, per scene, the say-lines and choices reached out of the total, and the scenes never entered. Coverage is information. It never fails the command.

### 9.4 Saved findings (K26)

Each finding is saved as `tests/findings/<rule>-<hash>.keiko`, where `<hash>` is the first 8 hex digits of the SHA-256 of its `decide` headers and step list, so branches that differ only in a `decide` keep separate files. A file that already exists is left alone, so a rerun adds nothing new. The case holds a comment with the finding's message, the branch's headers and steps, and a closing assertion that the finding does not occur (for example `expect notice none` or `expect no-log warn row 7`). The case therefore fails while the problem exists and passes once it is fixed, and the author keeps it as a regression test. *(Amended 2026-11-27: the digest also covers `decide` headers.)*

A finding with no closing assertion the case grammar can express is reported but not saved, because a case without one would pass while the problem exists (rule 29). This happens, for example, with a stuck park that has no say-line after it. *(Amended 2026-11-17.)*

A `keiko.focus.hidden` finding is saved with no closing assertion. The focus check (§4.3) runs in every take, so the saved case fails while the focus can go hidden and passes once it cannot. *(Amended 2026-11-27.)*

**One problem is one finding.** Exploration reports and saves a finding at most once per (rule, message) pair, keeping the first branch in walk order that hits it. A pack whose every branch replays the same failed asset load therefore yields one `keiko.log.row-<n>` finding, not one per branch, and a loop reached by two paths yields one `keiko.stuck` finding. The walk order and the budget accounting are unchanged. *(Amended 2026-11-18.)*

### 9.5 The menu walk (added 2026-11-27)

`--explore --menus` walks the menus instead of the story. It shares exploration's budget, replay, findings, saving and output. Only the moves, the visited rule, the findings it raises and the coverage differ.

- **Start.** A fresh take of the pack, settled on the title, or the end of case `--from ID`, inheriting its headers.
- **Stops.** A **stop** is the surface name, the focused control's id (or none) and the surface's control list (§3.2). A stop already reached is not expanded again. A slider step or any other change outside focus and the list therefore adds no stop.
- **Moves.** At each stop, the walk tries `press ArrowUp`, `press ArrowDown`, `press ArrowLeft`, `press ArrowRight`, `press Tab`, `press Enter` and `press Escape`, in that order. On the `play` surface, the only move is `press Escape`, because the story belongs to the story walk. The `error` surface has no moves. A move that exits the player ends its branch, and the exit is not a finding.
- **Order.** Breadth first, so a saved finding holds the shortest key sequence the walk found. Each branch is a fresh take replaying its own steps from the start, as in §9.1.
- **Unwinding.** From every stop on a surface other than `title` and `play`, the walk presses `Escape` up to four times. If none of those presses reaches `title` or `play`, the walk raises `keiko.unwind`. These presses count against the budget.
- **Drawing.** A move from a stop on the `settings`, `gallery` or `timeline` surface, or from a `confirm` stop that a drawn branch reached, runs as a take that draws (§13), with no frame written, so the focus check's visibility half (§4.3) covers the surfaces that scroll. Other moves and the unwinding presses do not draw. A machine with no fallback adapter walks without drawing. A finding from a drawn branch is saved with a closing `frame` step, so the saved case draws too. *(Added 2026-11-30, issue #263.)*
- **Findings.** The menu walk raises `keiko.panic`, `keiko.unsettled`, `keiko.focus.hidden` and `keiko.unwind`. Notices and log rows are the story walk's findings, so the menu walk does not raise them.
- **Saving.** `keiko.focus.hidden` is saved as §9.4 says. `keiko.unwind` has no closing assertion the case grammar can express, so it is reported but not saved (§9.4).
- **Coverage.** The summary lists, per surface, the controls the walk focused out of the controls listed, and names the ones never focused. As in §9.3, coverage never fails the command.

## 10. Output and exit codes (K27)

### 10.1 Text and JSON

Text is the default. With `--format json`, every mode prints one JSON document to stdout:

- `--take`: `{ "takes": [{ "case", "result": "pass" | "fail", "live", "failure": <finding> | null, "observation" }], "plugin": [<finding>] }`. `plugin` lists the errors that dropped the pack's look, empty when it stands; the takes still pass. *(Amended 2026-12-03, with #120.)*
- `--step` and `--observe`: `{ "result", "failure", "observation", "plugin": [<finding>] }`. *(Amended 2026-12-03, with #120.)*
- `--explore`: `{ "findings": [<finding> + "case": path], "coverage", "budget": { "limit", "used" }, "plugin": [<finding>] }`. An unsaved finding (§9.4) carries `"saved": false` in place of `case`, and the text form marks it `unsaved`. *(Amended 2026-11-17.)* With `--menus`, `coverage` is `{ "surfaces": [{ "surface", "focused", "listed", "never_focused": [id] }] }`. *(Amended 2026-11-27. Amended 2026-12-03: `plugin`, with #120.)*

A finding has the shape of the check's findings ([plugin family C3](plugin-family.md#5-pack-wide-check-and-preview)): `{ "file", "path", "rule", "message" }`. For a case, `file` is the case path and `path` is `line <n>`.

A run whose pack's UI plugin failed a rule judges it once, before its first take, and every take draws the reference plugin ([UI plugin spec](ui-plugin-spec.md#10-boot-failure-and-the-notice-r7-r14) §10): the look the player shows for that pack. Every mode — `--take`, `--step`, `--observe`, `--explore` with or without `--menus` — prints one `plugin:` line saying so, then the failing findings, and carries the same findings in its document's `plugin` array. Neither changes the exit code — the pack plays, so the cases and the walk are the evidence (rule 17). *(Added 2026-12-03, with #120.)*

### 10.2 Rule ids

`keiko.case.version`, `keiko.case.syntax`, `keiko.case.header-order`, `keiko.case.reference` (an unknown NPC, question, action, scene, state key, settings key, control id or fixture path, or a question id set for two NPCs, rule 38), `keiko.step.no-target`, `keiko.step.disabled`, `keiko.expect`, plus the §9.2 ids and `keiko.unwind` (§9.5). *(Amended 2026-11-27: `keiko.focus.hidden` and `keiko.unwind`.)* *(Amended 2026-11-29: `keiko.render.write`, a `frame` step whose PNG cannot be written. `keiko.render.unavailable` is a machine with no fallback adapter.)*

### 10.3 Exit codes

| Code | Meaning |
|---|---|
| 0 | Every take passed; a step applied; exploration found nothing. |
| 1 | A take failed or a case was invalid; a step failed; exploration found at least one finding, saved or not. |
| 2 | Usage error. |

## 11. Check and packaging

*Decided 2026-11-17: the check validates cases, and the demo pack ships its tests.*

- **Validation lives in the engine.** `unmei-engine` gains a Bevy-free `keiko` module: the case parser and the static checks of §2.2 and §10.2, returning findings. Every Keiko mode runs it before boot. When the plugin family's `--check` is built, it runs the same function over every case in `tests/` and reports its findings as errors.
- **Packaging.** The release archive already ships every tracked file of the demo pack, so `demo-pack/tests/` ships as worked examples. Nothing changes in [`scripts/package_lib.py`](../scripts/package_lib.py). If the package tests pin the file list, the build adds the new files to it.

## 12. The shared replay (K29)

Keiko owns the one replay that reaches a line offline. The plugin family's preview uses it.

- **`start <scene-id>`** begins play at the scene's first park with the pack's initial state, plus any `state` header overrides, and empty staging. It reaches the runner through the same seam the Timeline uses to restart a scene, so it is a fixture-level start, not a step.
- **The preview's flags map onto a generated case.** `--scene <id>` and `--at <scene>:<line>` become `start <scene>` followed by `advance` and `pick` steps up to the target line. `--state <file>` is a RON map in `state.ron`'s form, and becomes `state` headers. `--pick <n>,<n>,...` lists the 1-based option to take at each successive choice. A choice past the end of the list takes option 1. Decisions take their fallback unless the preview later adds a `decide` form. This replaces the formats [plugin family C4 and C5](plugin-family.md#5-pack-wide-check-and-preview) left open.

## 13. Slice 2: frames and position clicks (K14, K9)

- **`frame [name]`** renders the current frame through the headless render path on the software rasterizer (wgpu's fallback adapter: WARP on Windows, llvmpipe on Linux), at the 1280×720 reference size. It writes `<pack-parent>/<pack-name>.keiko/frames/<case>/<n>[-<name>].png` and prints the path. It never compares the frame with anything (K14).
- **`click <control>`** moves the cursor to the centre of that control's laid-out node and presses and releases the left button, so the hit test is the player's own. **`click <x> <y>`** does the same at reference coordinates. *(Amended 2026-11-28: the reveal and the failing click, below.)*
- **The reveal.** Before `click <control>` acts and before `expect control <id> rect` measures, Keiko scrolls the control's nearest scroll container until its node is in view, with the same scroll-into-view the Settings walk uses for the focused control. A node already in view stays where it is, and a control in no scroll container is left as it is. `click <x> <y>` scrolls nothing. *(Added 2026-11-28, issue #220.)*
- **A click that lands on nothing fails.** After the reveal, `click <control>` fails with `keiko.step.no-target` when the node's centre is still outside the 1280×720 screen or is clipped away by its scroll container. The finding names the control and the centre, and the step presses nothing. A control that a covering surface takes the click from still counts as a click that lands on a node, so rule 36 holds. *(Added 2026-11-28, issue #220.)*
- **`expect control <id> rect`** (§3.5) reads the same laid-out node `click <control>` aims at: the topmost visible node carrying the control's action. It compares geometry only, so fonts, colours and anti-aliasing never enter it, and K14 holds. *(Added 2026-11-27.)*
- **The render path** is the one the preview's software rendering ([plugin family C7](plugin-family.md#5-pack-wide-check-and-preview)) reuses. A machine with no fallback adapter fails `frame`, `click` and `expect control <id> rect` with `keiko.render.unavailable`. It does not fail the rest of the case's steps before them. *(Amended 2026-11-27: the rect assertion.)* *(Amended 2026-11-29: `keiko.render.unavailable` is reserved for a machine with no fallback adapter. A `frame` readback that does not land within 120 s ends with `keiko.unsettled`, like the other real-time waits, and a PNG write failure is `keiko.render.write`.)*
- **The focus check draws on what it sees.** In a take that draws, the focus check also requires the focused control to be in view (§4.3). It reads the node as the player left it, so the reveal above does not count. The menu walk draws on the surfaces that scroll (§9.5). *(Added 2026-11-30, issue #263.)*
- **CI.** The Linux `check` job installs the Mesa Vulkan driver for this slice.

**Where a frame lands and how it is numbered.** `<pack-parent>` is the folder that holds the real pack, so the frames sit beside it, never inside it, and outlive the take and its sandbox without `--keep`. In `<n>[-<name>].png`, `<n>` is the 1-based ordinal of the `frame` step in the case, so a rerun overwrites the same files. Every mode that runs a `frame` step writes its PNG, `--observe` and `--step` included, so rule 25's "never writes" means the case file. *(Amended 2026-11-18.)*

## 14. The gate and the docs (Done when)

- **Fixture packs.** The smoke checklist's recipes D, L, G and B become fixture packs under `app/tests/keiko/<name>/`, each with its own `tests/`. The S/K recipes (disposable sidecars and credential faults) run their cases over D's pack with their own fixtures, because every take already has its own sandbox. *(Amended 2026-11-18.)*
- **Menu states the demo pack cannot reach (slice 3, added 2026-11-27).** These packs and cases use only the grammar of §3:
  - **E** is a new fixture pack, `app/tests/keiko/e/`, that declares no Gallery entry and no Timeline order. Its cases open the empty Gallery from both doors and the empty Timeline. They check that `Enter` and every arrow leave the surface unchanged, and that `Esc` backs out.
  - **L** already declares a Timeline order. It gains a case that walks every card with `activate` and checks the walk's clamps at both ends.
  - **G** gains a case for the title's gallery door. The case opens the Gallery with `activate title.gallery`, activates every card, and presses each arrow from the first and last cards, checking the focus after each press.
  - Each pack also runs `--explore --menus` in the gate (below) and saves no finding.
- **Migrated cases.** Every smoke case that needs no real GPU, audio device or physical input becomes a case over a fixture pack. That means T1–T4, P1, S1–S3, K1–K4 (with `key-check` faults in place of network blocking), G2 without its visual check, R1–R3, L1–L2, M1, the input-ownership parts of M2, and B1. A1's held and slow answers become `decision-hold` and `decision-slow` cases.
- **The gate.** `app/tests/keiko_gate.rs` runs the built `unmei-play` (`CARGO_BIN_EXE_unmei-play`) with `--take` over the demo pack, and with `--explore --menus --budget 10000` over the demo pack and over each fixture pack (slice 3), and fails on a non-zero exit. It also holds the binary-level rules of §15 that need a real process: usage errors, isolation, case validation, determinism and sandbox cleanup. `app/tests/keiko_fixtures.rs` runs `--take` over each fixture pack, and `app/tests/keiko_rules.rs` runs the story walk, `--explore --budget N`, with the other behaviour rules over a copy of the demo pack. *(Amended 2026-11-27.)* The `check` workflow's existing test step runs it, so `check.yml` needs no new job for it.
- **The drawn menu walk (added 2026-11-30, issue #263).** A drawn take builds its own renderer, which costs several seconds each, and the demo pack's menu walk draws about 280 of its 445 takes (§9.5). Run in the test step, that would push the step past its time limit. So the gate's walks run with `WGPU_BACKEND=none`: they find no fallback adapter and do not draw, and they cost what they did before issue #263. The walk with drawing gets its own workflow, `.github/workflows/drawn-menu-walk.yml`. It runs on pull requests to `main` and pushes to `main` that touch the Rust code or the demo pack, and on demand. It stays out of `check.yml` so that file stays under the source-size limit. The job builds `unmei-play`, confirms that a rect assertion draws, then runs `--explore --menus --budget 10000` over a copy of the demo pack and fails on a non-zero exit. Its time limit is 90 minutes, with headroom over the walk's measured time. The maintainer approved this gate.
- **Docs.** The demo pack's `AGENT-GUIDE.md` gains a Keiko section and the Guide a Keiko page (K28). [`testing.md`](testing.md) names Keiko as the player-level end-to-end layer. The smoke checklist is retired, and its rendered, audio and physical-input checks become accepted unverified residuals (*amended 2026-11-17*, [K31](keiko.md#8-relation-to-other-work)). The [release runbook](release-runbook.md) gains the release run of §14.1. `GLOSSARY.md` gains the terms in [requirements §9](keiko.md#9-contracts-this-will-amend).

### 14.1 Release evidence (added 2026-11-17)

Keiko's takes are release evidence under [Keiko replaces the human walks](release-certification.md#keiko-replaces-the-human-walks-decided-2026-11-17). The release run uses the candidate's extracted `unmei-play` on each OS, not a source build: `--take` over the demo pack and over each fixture pack from the tagged source, and `--explore --budget 10000` over the demo pack, all with `--format json`. The release record keeps the JSON output. Any non-zero exit blocks the candidate.

## 15. Validation rules (the build's test list)

**Slice 1**

1. The launch grammar accepts each §1 form and rejects with exit 2: two modes together, `--live` without `--take`, `--budget` without `--explore`, `--dev` with a mode, `--step` without `STEP`, and a malformed `ID`.
2. A Keiko mode creates no window and never writes or reads the real pack's sidecars or the user's credential file. A test points `APPDATA`/`XDG_CONFIG_HOME` at a canary folder and asserts it is untouched.
3. Version line: `keiko 1` parses; a missing line, `keiko 2` and `keiko x` fail with `keiko.case.version`.
4. A header after a step fails with `keiko.case.header-order`. Each kind of unknown reference fails with `keiko.case.reference` before boot.
5. The same case run twice gives byte-identical JSON output (determinism).
6. `advance` on a revealing line finishes the reveal; a second `advance` moves on. With `setting play.text_speed 0`, one `advance` moves on.
7. `wait 2s` with auto on advances a say-line after its 2.0 s dwell and not before (`wait 1.98s` leaves it).
8. A Notice expires after its lifetime under `wait`, and not without it.
9. `pick "text"` with zero or two matching options fails with `keiko.step.no-target`. `activate` on a disabled control fails with `keiko.step.disabled`.
10. Every `MenuFocus` variant maps to exactly one control id, and the reverse.
11. An intent goes through input ownership: with the Monitor open (`dev`, `press F3`), `new-game` does not start play.
12. A held key at a load is quarantined until released, matching the player's rule.
13. `decide ace.greet cold` lands on `cold`. An unset decision lands on the fallback, with the player's categorical fallback log line and no Notice.
14. `decision-hold` keeps `expect decision pending` across waits, `menu` turns it `held`, and `release-decision` then `menu` lands it.
15. `decision-slow ace.greet 3s` lands only after `wait 3s`.
16. `decision-error ... refusal` lands on the fallback with the refusal diagnostic.
17. Every `key-check` verdict produces the Settings key row state the [Decisions settings](title-and-menu.md#decisions-settings) contract names.
18. `write-blocked slot-1` makes a save show the save-failure Notice and leaves the old slot's bytes unchanged. `unblock slot-1` then lets the save land.
19. `asset-missing` and `asset-corrupt` produce the asset rows' log lines and no Notice. The original pack's assets are never written.
20. `pack-file-missing pack.ron` reaches the error screen with `expect surface error`.
21. Fixtures land at their sidecar paths, and a take without fixtures starts with no slots, no read log and Continue disabled.
22. A take leaves no folder behind without `--keep`, and leaves exactly its take folder with `--keep`.
23. A system that panics (a test-only plugin in a test build) ends the take with `keiko.panic` and the next take passes.
24. A world that never becomes quiet ends with `keiko.unsettled` after 600 frames. A world that waits only on an asset load or a key check ends with `keiko.unsettled` after 120 s.
25. `--step` appends only a step that passed, creates a missing case with its version line, and leaves the file byte-identical on failure. `--observe` never writes the case file; a `frame` step still writes its PNG (§13). *(Amended 2026-11-18.)*
26. A case built by `--step` passes under `--take` unchanged.
27. Exploration of the demo pack reaches both choice options and every landing key of `ace.greet`, and saves no finding.
28. Exploration of a fixture pack with a missing sprite, an unreachable label and a scene that loops forever saves one `keiko.log.row-*` and one `keiko.stuck` finding, and lists the label as unreached coverage, not as a finding.
29. Each saved finding fails under `--take`, and passes once the fixture is repaired.
30. A rerun of exploration writes no new files.
31. The same budget gives the same findings and coverage. A smaller budget reports `budget spent`.
32. `--take --live` without `NANOGPT_API_KEY` exits 2. With a key (run only by the live test, like `app/tests/live_decision.rs`), a set landing is still used and the result is marked `live`.
33. `start first_meeting` with a `state` override settles at the scene's first park with that state.
34. The demo pack's cases and the fixture packs' cases pass under the gate.

**Slice 2**

35. `frame` writes a 1280×720 PNG at the documented path on the software rasterizer.
36. `click title.new-game` starts play through the hit test. `click` on a covered control does nothing, as for a player.
37. With no fallback adapter, `frame` fails with `keiko.render.unavailable`.

**Slice 1, added 2026-11-17** *(numbered after slice 2 so that earlier rule numbers stay stable)*

38. A case that sets `decide` or a decision fault for one question id on two different NPCs fails with `keiko.case.reference` before boot. The [resolver seam](adr/0009-decision-resolver-seam.md) identifies a decision point by its question id alone, so the take could not tell the two apart.

**Slice 3, added 2026-11-27**

39. Fixture pack E's cases pass: on the empty Gallery from both doors and on the empty Timeline, `Enter` and every arrow leave the observation unchanged, and `Esc` backs out to the door.
40. The menu's walk function (§3.1) gives the same focus as the player's input for every walk key, from every focus, on every surface the fixture packs reach. The player's menu input calls that function, and no other code moves the focus for a walk key.
41. `activate` reaches every control on every control list that the fixture packs' cases reach, except the pointer-only controls (§3.2). Each route is the shortest one, ties broken by the walk-key order, and Keiko presses no other key. For example, `activate overlay.timeline` from the slot grid's first card presses `Tab` four times, then `Enter`.
42. `activate settings.back`, `activate legacy.cancel` and `activate` on a control no route reaches each fail with `keiko.step.no-target`, naming the starting focus and the number of stops searched, and press nothing.
43. In a take that draws, every control on the control list of every surface the fixture packs reach has a visible laid-out node. The overlay's Settings, Gallery and Timeline lists hold `overlay.save-tab` and `overlay.load-tab`, and the title's door lists do not.
44. A test-only plugin that moves the focus onto a control the surface does not list (such as `overlay.resume` on the Gallery after `ArrowDown` from the last card) fails a take with `keiko.focus.hidden` at that step, in every mode.
45. Under the same plugin, `--explore --menus` raises only `keiko.focus.hidden` findings, one per distinct stop it reaches the defect from, and saves each one. Each saved case fails under `--take`, and passes once the plugin is removed. *(Amended 2026-11-27, in the build: the Gallery's two doors are two stops, so the plugin yields more than one finding.)*
46. A test-only plugin that makes `Esc` inert on the Settings view makes `--explore --menus` report only unsaved `keiko.unwind` findings, one of them for the Settings surface. *(Amended 2026-11-27, in the build: a confirm over Settings unwinds into the same inert view.)*
47. `--explore --menus` over the demo pack and over each fixture pack saves no finding, and a rerun gives byte-identical JSON. The same budget gives the same findings and coverage, and a smaller budget reports `budget spent`.
48. `--menus` without `--explore` exits 2.
49. `expect control title.new-game rect` with the node's own geometry passes. It fails with `keiko.expect` when any value is off by more than the tolerance, and reports the observed rect. An absent control reports `absent`. With no fallback adapter, it fails with `keiko.render.unavailable`.
50. A rect with a negative value, a tolerance without a number, or fewer than four numbers fails with `keiko.case.syntax`.
51. `wait 1e20s` and `fault decision-slow ace.greet 1e20s` fail with `keiko.case.syntax` on their line and do not panic.
52. `wait 61s`, `fault decision-slow ace.greet 61s` and `advance 1001` each fail with `keiko.case.syntax` on their line. `wait 60s` and `advance 1000` parse.
53. In the Settings view, through the title's door and the overlay's, `settings.back` lies within 1280×720 at scroll 0, and every other control on the list lies within 1280×720 once its scroll container has revealed it. *(Added 2026-11-28, issue #220.)*
54. `activate title.settings`, then `click settings.clear-key` scrolls the control into view and clicks it, so its action runs. `expect control settings.clear-key rect` reports the revealed node's rect, not the one at scroll 0. *(Added 2026-11-28, issue #220.)*
55. A `click <control>` whose node's centre cannot be brought inside 1280×720 fails with `keiko.step.no-target` and presses nothing. *(Added 2026-11-28, issue #220.)*
56. `click nan nan` and `click inf 0` each fail with `keiko.case.syntax` on their line. *(Added 2026-11-29, issue #234.)*
57. A `frame` readback that does not land within 120 s ends with `keiko.unsettled`, and a PNG that cannot be written ends with `keiko.render.write`. Neither is `keiko.render.unavailable`. *(Added 2026-11-29, issue #234.)*
58. Two consecutive pending waits in one settle each get their full limit, counted from when each begins. *(Added 2026-11-29, issue #234.)*
59. In a take that draws, a test hook that holds the Settings scroll away from the focus fails the take with `keiko.focus.hidden` at that step. The finding names the control, its scroll viewport and the rect it measured. *(Added 2026-11-30, issue #263.)*
60. In a take that draws, a focused control that its scroll viewport clips in half fails with `keiko.focus.hidden`. *(Added 2026-11-30, issue #263.)*
61. In a take that draws, a focused control that lies outside 1280×720 fails with `keiko.focus.hidden`, and the finding names the screen and the rect. *(Added 2026-11-30, issue #263.)*
62. The same take passes once the focus is in view, and a take that does not draw passes under the same hooks. `expect control <id> rect` on a control below the fold, followed by a step that leaves the focus where it was, does not fail the check. *(Added 2026-11-30, issue #263.)*
63. `--explore --menus` draws on the Settings, Gallery and Timeline surfaces. Under rule 59's hook it raises `keiko.focus.hidden` naming the scroll viewport, and it saves each such finding with a closing `frame`, so the saved case draws. Over the demo pack and each fixture pack it still saves no finding (rule 47). *(Added 2026-11-30, issue #263.)*

## 16. Amendments

Each of these was amended in place on 2026-11-17, with a dated pointer to the section here:

- [Plugin family C4 and C5](plugin-family.md#5-pack-wide-check-and-preview): the preview's replay and its `--pick` and `--state` formats are Keiko's (§12).
- [Plugin family §8](plugin-family.md#8-contracts-this-will-amend): `--check` validates `.keiko` files (§11).
- [Plugin readiness §4](plugin-readiness.md#4-suggested-spec-order): Keiko is specified first.
- [UI plugins R25](ui-plugins.md#8-versioning): control names reuse the Keiko control ids (§3.2).
- [Pack layout](content-format.md#2-pack-layout): the optional `tests/` folder.
- [Crate boundaries](architecture.md#crate-boundaries-and-invariants): the engine's `keiko` module and `unmei-play`'s Keiko modes.
- [Testing policy](testing.md) and the [smoke checklist](testing-human-smoke.md): the pointer to the layer that will take over the automatable cases. The text itself changes with the build (§14).
- **2026-11-18:** §3.2's control table gains `overlay.exit-to-title` (the rail control was mouse-only), §3.5's failing `log`/`no-log` assertion reports the log line it found, §9.4 reports one problem once instead of once per branch, and §14's fixture-pack set is D, L, G and B with the S/K cases over D's pack.
- **2026-11-18 (slice 2):** §13 numbers a frame by its step's ordinal, writes a PNG in every mode that runs the step and puts the frames beside the real pack, and rule 25's `--observe` sentence now means the case file.
- **2026-11-19:** §4.1's take session log holds the version header only, because a take installs no global log subscriber. §3.5's `log`/`no-log` assertions and §5's `log` field read the take's failure lines (`unmei::failure`, `error` and `warn` only), not the session log, so `expect log info` never matches and `expect no-log info` always passes. The grammar and the case version are unchanged.
- **2026-11-24:** §3.2 gains the play frame's five quick-row ids, which the row's controls are reached by while play is up. The grammar and the case version are unchanged.
- **2026-11-26:** §3.2's Settings row scopes `settings.back` to the title's door: Default look §4 moved the contents page's way out to its left column, so the Settings section the page draws has no back control and a case asserting one there reads it absent. The grammar and the case version are unchanged.
- **2026-11-26 (#117):** §3.2's control lists end with the contents page's foot for the Gallery and the Timeline, whose walks continue onto it, and an empty view reaches that foot on any arrow. The change is additive, so the case version stays 1.
- **2026-11-27 (slice 3, issue #179):** The maintainer decided all five of the issue's proposals, built in the order fixture packs, planned routes, menu walk, focus check, layout assertions. The decisions were layout assertions without golden images, so K14 holds; one rule id, `keiko.focus.hidden`, for the walk and the always-on check; and the menu walk as a mode of `--explore`. The changes:
  - §1 gains `--menus`.
  - §3.1's `activate` plans its route over the menu's one walk function.
  - §3.2 defines the control list, adds the sub-views' top-bar ids and names the pointer-only controls.
  - §3.5 and §13 gain `expect control <id> rect`.
  - §4.3 gains the focus check.
  - §9.2 and §10.2 gain `keiko.focus.hidden`, and §10.2 gains `keiko.unwind`.
  - §9.4 saves `keiko.focus.hidden` without a closing assertion.
  - §9.5 is new.
  - §14 gains pack E, the new G and L cases, and the gate's menu walk.
  - §15 gains rules 39–50.

  Every change is additive, so the case version stays 1.
- **2026-11-27 (slice 3 build):** §4.3 counts a card focus on an empty Gallery or Timeline as no focus, and rules 45 and 46 expect one finding per distinct stop instead of exactly one. The [requirements](keiko.md) K11, K23, K24 and K25 are amended in place, and the [glossary](../GLOSSARY.md) entries for Exploration and Finding name the menu walk.
- **2026-11-27 (issues #184, #194):** A duration too large for `Duration` is a `keiko.case.syntax` finding instead of a panic. The maintainer decided that `wait` and `decision-slow` take at most 60 s, that `advance` takes a count of at most 1000, and that going over a limit is a parse-time `keiko.case.syntax` finding. §3.1 and §3.4 state the limits, and §15 gains rules 51 and 52. The grammar is unchanged, so the case version stays 1.

- **2026-11-27 (issue #195):** Seven statements now follow the code, and the maintainer decided that the docs follow the code on both open rows. §9.1 and the glossary say the story walk is breadth first. §10.3 says exploration exits 1 on any finding, saved or not. §9.2's `keiko.stuck` is a park whose every move lands on an already reached park, with the hub consequence stated. §5.1 gains the `live` field. §3.3 lists the fixed key names. §3.2 names `focus_ids` in `app/src/keiko/controls.rs`. §14 says what `keiko_gate.rs`, `keiko_fixtures.rs` and `keiko_rules.rs` each run. No behaviour changes, so the case version stays 1.
- **2026-11-28:** The sandbox pack skips any `.git/` folder and copies only regular files under the 16 MiB pack file limit (§4.2). Fixture and fault paths must stay inside their folder (§7.1). A case whose paths stay in `tests/` and the pack is unchanged, so the case version stays 1.

- **2026-11-28 (issue #220):** The maintainer decided that Settings' back control is pinned outside the scroll ([title-and-menu §5](title-and-menu.md#5-settings-from-the-title)), that `click <control>` and `expect control <id> rect` reveal the control before they act or measure, and that a `click` that lands on nothing fails with `keiko.step.no-target`. §3.5's `rect` row and §13 are amended, and §15 gains rules 53–55. No rule id is added, so the case version stays 1.
- **2026-11-29 (issue #240):** §9.1 states the story walk's 1–9 option cap, which the code has followed since issue #191. No behaviour changes, so the case version stays 1.
- **2026-11-29 (issue #234):** The maintainer decided that a `frame` readback that does not land within 120 s ends with `keiko.unsettled` and that a PNG write failure gets the new rule id `keiko.render.write`. A settle wait counts its limit from when it begins, `click` refuses a non-finite coordinate with `keiko.case.syntax`, and §15 gains rules 56–58. The id is additive, so the case version stays 1.
- **2026-11-30 (issue #263):** The maintainer decided that the focus check also requires the focused control to be in view in every take that draws, that the menu walk draws on Settings, Gallery and Timeline, that the rule id stays `keiko.focus.hidden`, and that in view means wholly inside the nearest scroll container's visible box and the 1280×720 screen, within 1 pixel. §4.3, §9.5 and §13 are amended, and §15 gains rules 59–63. Because the drawn walk costs tens of minutes, the maintainer then decided that it runs in its own CI job and that the test step's walks stay undrawn, which §14 records. No rule id is added, so the case version stays 1.
- **2026-12-01:** The sandbox also copies the pack's one-time legacy save, so a take can reach the import entry the player sees, and the preview can frame it (issue #118, §4.2). The original file is never touched.
- **2026-12-19:** [Stage plugin spec §14 and §15](stage-plugin-spec.md#14-fixtures-keiko-the-showcase-and-the-docs) add `settings.reduce-motion` to the Settings control ids (§3.2), `play.reduce_motion` to the `setting` keys (§2.2), and `expect sprite <npc> <pose> at <position>` to the assertions (§3.5). The case grammar stays at version 1.
- **2026-12-19 (language packs slice 1, #360):** The Backlog adds `play.log` and `contents.section.backlog` to the control ids (§3.2), and the contents page's `Tab` walk gains its Backlog section. The grammar and case version stay 1.
- **2026-12-19 (language packs slice 3, #365):** `setting language <tag>` and `settings.language` join the header keys and Settings control ids (§2.2, §3.2), per [language pack spec §10](language-pack-spec.md#10---check---preview-and-keiko-c1c5). The grammar and case version stay 1.

The requirements' list also names `check.yml`. It needs no change, because the gate is an integration test (§14).

## 17. Out of scope

Everything in [requirements §11](keiko.md#11-out-of-scope). Also: a `decide` form for the preview, and running takes in parallel. *(Amended 2026-11-17: Keiko results as release evidence moved into scope, §14.1. Amended 2026-12-19: choosing a language for a case is built as `setting language <tag>` at version 1, [language pack spec §10](language-pack-spec.md#10---check---preview-and-keiko-c1c5).)*
