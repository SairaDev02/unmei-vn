# unmei-engine

A minimal Bevy-based visual-novel runtime where NPC responses are chosen at play time by NanoGPT Decisions, plus an offline authoring CLI. This glossary covers the vocabulary shared by the runtime, the CLI, and authored packs.

## Language

### Content & packs

**Content pack**:
A directory in the pack layout (manifest, state, scenes, npcs, assets) holding everything one game needs to play.
_Avoid_: game folder, mod, project

**Manifest**:
The pack's `pack.ron`: pack name, entry scene, and the optional `tagline`, `title_backdrop` and ordered `scenes` list.
_Avoid_: pack config, header

**Default pack**:
The `demo-pack` content pack in the folder that holds the player executable, played when no pack directory is given. Never resolved from the working directory.
_Avoid_: bundled pack (when meaning the lookup rule), `examples/demo-pack` (the repository copy)

**Entry scene**:
The scene the runtime loads first, named by the manifest.

**Declared scene order**:
The manifest's optional ordered `scenes` list — the pack's declared play order and the only order any consumer reads. Absent or empty (`scenes: []`) means no declared order: the pack plays as today with no timeline, and no order is derived.
_Avoid_: chapter list, scene index

**Plugin kind**:
A class of optional data folder a content pack may hold, each with its own manifest, format version and static rules: a UI plugin in `ui/`, a stage plugin in `stage/`, an authoring profile in `author/` and a language pack in `lang/<tag>/`. A pack names no kind in `pack.ron`; the folder's presence selects it, and a kind that fails falls back to its own default without failing the pack.
_Avoid_: mod, addon, extension, theme

**Language pack**:
One `lang/<tag>/` folder beside `pack.ron` that translates a content pack's interface copy and content into one language: a required `lang.ron` with the language's display name and optional `pack_name`, `tagline`, `speakers`, `values` and `copy` maps, plus optional `scenes/<scene_id>.ron` files of say-line and choice translations. Each language loads and validates independently, and a partial one shows its source-language text for missing entries. The author reference is `docs/language-pack-format.md`.
_Avoid_: translation folder, locale, localization pack, language plugin

**Stale translation**:
An entry in a `lang/<tag>/` folder that matches no current source content: a scene file naming no loaded scene, a say-line or choice key missing from its scene, a speaker key no say-line uses, a tagline when the pack has none, or a state-value key absent or not a string in `state.ron`. Stale entries never show at runtime and each reports a `lang.stale` warning.
_Avoid_: orphan translation, unused key, outdated entry

### Scripts

**Scene**:
One `.unmei` file of dialogue and commands; its id is its filename stem.
_Avoid_: script file, chapter, level

**chapter** (retired alias):
An older name for a scene, not a separate content unit. Use **Scene** for the content and **Timeline** for the scene-selection surface.

**Say-line**:
A line of the form `Speaker: text` — the only construct not introduced by a keyword.
_Avoid_: dialogue line, text line

**Run**:
A maximal contiguous block of say-lines between non-say-line lines (a command, a flow line, or a scene end) — the unit a single `unmei author draft` invocation rewrites.
_Avoid_: passage, block, segment

**Label**:
A named position in a scene that `jump` targets; names may contain dots (e.g. `reply.warm`). Labels are scene-local.
_Avoid_: marker, anchor

**Player choice**:
A `choice`/`end` block presenting options the player picks between; each option targets a label.
_Avoid_: menu, branch

**Conditional**:
An `if` / `else` / `endif` block in a scene that plays one of two line groups based on the state map.
_Avoid_: branch (the `choice` avoid-list already claims it), if-statement

**Condition**:
The `<state key> <op> <literal>` test a conditional evaluates.
_Avoid_: predicate, expression

**State map**:
The flat key-value map declared in `state.ron`, mutated by `set`, `add` and `sub`, referenced by `{var}` interpolation and by decision requests. Keys are declared before use.
_Avoid_: variables, game state, save data

**Persistent key**:
A key in `state.ron` that `pack.ron`'s `persistent_keys` names. It lives in the progress file, survives New Game and save-slot loads, and is never stored in a save slot.
_Avoid_: global variable, meta flag

**Named ending**:
An ending declared in `pack.ron`'s `endings` list and reached by an `ending <id>` command. Reaching it records its id in the progress file and closes the live session on advance.
_Avoid_: ending flag, route clear

### Saving

**Sidecar**:
A file beside the pack directory, named after it — `<pack-dir>.<suffix>`. The save slots, the read log, the settings file and the session log are sidecars; the credential file in the user config directory is deliberately not one, so a shared pack directory never carries the key. The naming rule and the atomic write are one shared idiom, not one per class.
_Avoid_: companion file, metadata file, save-adjacent file

**Save slot**:
One of the four fixed save files beside the pack — three manual slots the player writes and one autosave the game writes.
_Avoid_: save file, savegame, checkpoint

**Autosave**:
The game-written save slot, refreshed at a scene crossing, a resolved player choice or a model-answered decision; an authored fallback alone does not refresh it. Load-only, never a save or import target.
_Avoid_: quicksave, checkpoint

**Legacy save**:
The slice's single `<pack-dir>.save.ron`, offered once in the overlay for import into a manual slot, then renamed aside.
_Avoid_: old save, migration file

**Unreadable slot**:
A save slot that refuses to load — its bytes fail to decode, its version is newer than the build, its IO fails, it names a scene the pack lacks, or it fails a semantic check (a `pc` outside its scene, a wait parked at `pc == 0`, an undeclared state key, a wait that does not match its line). Never auto-deleted, and still overwritable.
_Avoid_: corrupt save, broken save

**Progress file**:
The fourth persistence class (`<pack-dir>.progress.ron` in portable mode, or inside `<data_dir>/unmei/games/<id>/` for a game bundle). It stores unlocked named endings and persistent keys with an additive version floor.
_Avoid_: unlock file, meta save, profile file

### Reading

**Read log**:
The pack-adjacent `<pack-dir>.read.ron` recording what the player has read in one pack: the say-lines seen, keyed by scene and authored source line, and the scenes visited. Player knowledge — not a save, not a preference, and not the progress file (which stores unlocked endings and persistent keys): one per pack, versioned, never auto-deleted, and New Game deliberately does not reset it; an unusable file means everything unread rather than an error.
_Avoid_: seen-text database, completion tracker

**Visited scene**:
A scene the player has played in — entered with New Game or Continue, crossed into by a jump, or restored by a load — recorded in the read log.
_Avoid_: unlocked scene, completed scene, opened scene

**Arrival status**:
Whether the say-line at the player's current park was read *before* this visit: captured on the park transition, before that frame's mark lands, and held for that park's duration only — never across a park change, a load, a New Game or a Timeline jump. It is what the seen skip reads, so the line on screen is skippable only when it was already read.
_Avoid_: read state, first-visit flag, seen flag

**Skip**:
The in-play fast-forward: one step every `SKIP_DWELL_SECONDS` (0.05 s) that completes any reveal, holds the line whole and advances. It only ever advances say-lines, never passes a choice or decision wait or a scene end, and never chooses, resolves or writes anything but the read log's own marks. Two controls: a `Tab`-toggled seen skip and a held `Ctrl` force skip.
_Avoid_: fast-forward, FF, auto-advance

**Seen skip**:
The `Tab`-toggled skip, gated by the read log: it can only run while the parked line was read before this visit, and it ends at the first unread say-line, at any park that is not a say-line, and at a load, a New Game or a Timeline jump. Any player input ends it.
_Avoid_: read-tracked skip, safe skip

**Force skip**:
The held-`Ctrl` skip: every say-line, read or not, holds at any park it cannot pass and resumes while the key is held. It writes no read marks, but the scenes it crosses are still visited.
_Avoid_: hard skip, brute skip, FF

### Pause & menu

**Menu overlay**:
The single Esc-toggled pause surface: the contents page whose left column opens the Save and Load ledger, the Settings view holding audio and player-comfort settings, the gallery of the pack's declared images, and the Timeline of its declared scenes.
_Avoid_: pause menu, options screen, main menu

**Presentation pause**:
What Esc does: freezes player input and shows the menu without advancing the script or cancelling an in-flight Decisions request; a completed decision answer is held until resume.
_Avoid_: game pause, suspend, halt

**Input ownership**:
The app's single boundary for who receives player input: the ordinary app surfaces unless a topmost claimant takes the frame, in which case play/menu/shortcut dispatch, focused editing, clipboard paste and Settings drag are suppressed — while physical release tracking (an already-held skip key) keeps running.
_Avoid_: input mode, focus grab, capture

**Title screen**:
The gated boot surface shown after a successful pack load and reachable again from Settings: Continue, New Game, Settings, Gallery and Quit, over a play path frozen exactly as the menu overlay freezes it.
_Avoid_: main menu, start menu, home screen

**Gallery**:
A fourth view on the pause surface: it shows the pack's declared images as a grid of cards, one of which can be shown full-window, and is opened from the title screen's `Gallery` row and the contents page's `Gallery` entry; opening it changes nothing about the session.
_Avoid_: asset browser, image viewer, art book

**Timeline**:
The pause surface listing a pack's scenes in its declared order, with visited scenes selectable and unvisited scenes hidden as `???`. Selecting a visited scene starts it from the beginning with the current state and staging carried over — not a historical rewind.
_Avoid_: chapter timeline, chapter select, scene history

**Backlog**:
The contents page's scrollback of the live session: the say-lines shown, the choices picked and a `<npc_id> decided` marker per resolved decision, newest last, at most 200. Held in memory only, cleared when New Game, a load or a Timeline jump replaces the position. Not the read log, which records what was ever read, not the order.
_Avoid_: history, log screen, rollback

**Still view**:
The gallery's one sub-view: a single entry shown full-window over the gallery's backdrop, with its label as the caption; `←`/`→` browse the entries and `↑`/`↓`, `Esc` or a click return to the grid. Inert — it never advances the script or writes anything.
_Avoid_: lightbox, viewer, full-screen mode

**Gallery entry**:
One image a pack declares: a background id named by a `bg` line or by the manifest's `title_backdrop`, or a sprite `(npc, pose)` pair named by a `sprite` line. Repeated declarations of the same image are one entry, and an entry is shown under its own label — a background's raw id, or a sprite's `npc · pose` pair.
_Avoid_: asset, thumbnail, card (the card is the surface that draws an entry)

**Placeholder frame**:
What a gallery card and the still draw for an entry whose image is missing or undecodable, and while its file is still loading: the art box with a faint 1px solid outline (Bevy 0.19's UI has no dashed-border primitive) and the entry's label beneath it, with no marker, glyph or Notice; the failure reaches the log once per path under the background/sprite rows.
_Avoid_: fallback image, error frame, missing-art icon

**Title backdrop**:
The optional full-window image a pack supplies behind the title screen, named by the manifest's `title_backdrop` and resolved exactly like a scene background (`assets/backgrounds/<id>.png`); without one the neutral gradient stands, and a missing or undecodable file degrades to it silently.
_Avoid_: title art, splash image, hero image

**Tagline**:
The optional one-line pack-supplied copy under the title screen's wordmark, carried by the manifest's `tagline`; a pack writes natural case and the title renders it uppercased.
_Avoid_: subtitle, blurb, strapline

**Live session**:
The in-memory play state since the player entered play this launch — resumed by the title's Continue, frozen while the title or the menu overlay is up, cleared by app exit; not a save slot and never persisted.
_Avoid_: run, playthrough, game session

### UI plugins

**UI plugin**:
A pack's optional `ui/` folder: a manifest, tokens and one tree per restyled surface, which replaces the reference plugin's look for those surfaces and leaves the rest to it. Absent is not a failure; one that breaks a format or layout rule is dropped whole and the reference look draws instead.
_Avoid_: theme, skin, stylesheet

**Reference plugin**:
The plugin embedded in the player that draws variant E, the default look, for a pack with no `ui/` and for one whose plugin failed. A pack cannot edit it, only replace its surfaces one file at a time.
_Avoid_: default theme, built-in skin

**Plugin renderer**:
The player's one path that turns a surface tree into scene nodes: it spawns the authored look, binds slots, lists and controls to the surface owner's state, and repaints a control's states. Every surface is drawn through it, so the player keeps no hand-written copy of a surface.
_Avoid_: UI engine, tree builder

**Copy key**:
A dotted name for one interface string — `title.continue.empty`, `confirm.overwrite.prompt` — owned by the engine's copy table, whose default text is the player's own wording. A plugin may override the text and must keep the key's placeholders; pack content never goes through one.
_Avoid_: label id, translation key

**Interface event**:
One of the eleven named events the player sends when an interface action happens: picking a choice, moving focus, pressing a control, opening the menu, closing the menu, going back a level, showing a confirm, advancing a say-line, resolving a decision, completing a save or completing a load. One system turns each event into its sound; no site plays audio directly.
_Avoid_: UI sound event, action trigger

**Speaker style**:
A `speakers` entry in a UI plugin's `tokens.ron` that restyles one speaker's name and prose, the name tab, the reveal pace and a voice blip. Its key uses the speaker match, and every field is optional.
_Avoid_: character theme, voice style (that is the authoring profile's prose guidance)

**Voice blip**:
The short sound a speaker style names to play once per revealed character of a say-line, at most one every 50 ms, skipping whitespace and Unicode punctuation. It plays on the SFX channel while the Voice blips setting is on, and is silent at Instant, during text skip, and after a press completes the line.
_Avoid_: typing sound, syllable blip, key click

### Stage plugins

**Stage plugin**:
The optional `stage/` folder of a content pack: `stage/stage.ron` and the PNG images it names, defining the five positions, the `auto` arrangement, per-NPC offsets, mirroring and idle loops, background fit, image overrides and treatment, looks, speaker focus, tracks, transitions, `fx` effects and ambient loops. A pack with no folder draws the reference stage; a stage plugin with any error is dropped whole, so the reference stage draws while the pack still plays and the UI plugin still loads.
_Avoid_: stage config, staging plugin, background plugin

**Reference stage**:
The built-in stage the player draws when a pack has no `stage/` folder or its stage plugin failed: a 1280×720 background stretched to the frame, the five positions at x = −480, −240, 0, 240 and 480 on y = −120 at scale 1 and layer 0 without mirroring, the `auto` arrangement of spacing 240, and instant changes with no looks, focus, effects, tracks or loops. The stage counterpart of the reference plugin.
_Avoid_: default stage, fallback stage, default layout

**Look**:
A named stage-wide treatment in a stage plugin's `looks` map: a tint, brightness, saturation and vignette applied on top of the background's own treatment across the background, sprites and ambient overlays. One look is active at a time; a `look_on` effect replaces it, a `look_off` effect switches it off, and the active look survives background changes, scene jumps and saves.
_Avoid_: filter, palette, color theme

**Ambient loop**:
A named looping PNG overlay in a stage plugin's `ambients` map, drawn above the sprites and below the text box on a period of at least 400 ms. It runs while a background that lists it shows or after an `ambient_on` effect until an `ambient_off`, runs on real time, and is held at its first keyframe while Reduce motion is on.
_Avoid_: weather effect, particle layer, background animation

**Idle loop**:
One NPC's `idle` loop in a stage plugin's `npcs` entry: a UI-plugin loop that poses that NPC's sprite while the sprite is on stage, on the period, keyframes and easing a loop states, and held at its first keyframe while Reduce motion is on.
_Avoid_: idle animation, breathing loop, blink loop

**Sprite track**:
One of the three one-shot tracks a stage plugin defines for sprites: `appear` plays when a sprite first enters the stage and must end at rest, `hide` starts at rest and removes the sprite at its end, and `move` slides a placed sprite to its new position. Each is evenly spaced keyframes with a duration and a `linear` or `ease-in-out` easing; a pose change stays instant, and a key press, text skip and Reduce motion cut the track to its end.
_Avoid_: sprite animation, sprite effect, tween

**Transition**:
A named pair of tracks in a stage plugin's `transitions` map: `from` plays on the outgoing background and `to` on the incoming one, with the stage's clear colour behind both. `bg <id> with <name>` picks one, `bg <id>` uses `default_transition`, and an unknown name is `stage.transition.unknown`.
_Avoid_: background fade, crossfade, wipe

**Speaker focus**:
A stage plugin's optional `focus` entry: the brightness and saturation the sprites that are not speaking draw with while a say-line whose speaker matches a sprite on stage is shown. Narration, an unmatched speaker, a choice and every menu leave every sprite unfocused, and the reference stage has no focus.
_Avoid_: dimming, highlight, active speaker

### Failures

**Dev mode**:
The app-lifetime developer affordance policy shared by Monitor and the F5/F9 manual-slot-1 shortcuts, separate from the Monitor's visibility and from player save/load controls.
_Avoid_: debug menu, developer settings, Monitor mode

**Monitor**:
The developer-only, in-window viewer of the current app launch's diagnostic log stream, reachable over any runtime surface without introducing a presentation pause — not the player-facing Notice or a performance-telemetry surface.
_Avoid_: console, output logger, debug menu

**Monitor line**:
One diagnostic event as presented by the Monitor, irrespective of how its text wraps on screen.
_Avoid_: console row, physical line, log record

**Monitor admission**:
A completed Monitor line's insertion into the pending completed queue — not the earlier formatter reservation — where its monotonic identity, elapsed time and any truncation are stamped; ordered newest-last with no cross-producer causal order.
_Avoid_: reservation time, callback start order, timestamp sort

**Monitor handoff staging**:
Completed Monitor lines removed from the pending queue for ingestion but still charged against the 256-slot pending cap until retained history owns each payload.
_Avoid_: uncharged staging, second pending buffer

**Monitor projection**:
The Monitor's bounded display view over the one shared retained history — the exact case-sensitive `unmei::` targets by default, or every surviving admitted event under **Show everything** — never a second buffer, a capture reset or a filter on the capture itself.
_Avoid_: log copy, second buffer, upstream filter

**Monitor reading anchor**:
The top visible retained event's admission identity plus the within-row reading offset a non-following Monitor reader holds, so arrivals, hiding/reopening, a filter refresh and a rewrap never move the reader or resurrect evicted text. The offset is measured against the anchor row's actual laid-out extent (its per-column wrapping), so the stored top-visible event matches the rendered reading position rather than a guessed line height. Its loss is acknowledged in place as **`older lines expired`**. While a restarted projection is still locating the anchor, the reader is in its **locating state**: the body shows a local `locating your position…` placeholder under `updating view` instead of presenting the newest matching rows as the anchor's location.
_Avoid_: scroll position, line number, pixel offset, second history

**Held-input quarantine**:
The keys and pointer buttons held during a Monitor ownership frame, remembered until each is physically released and pressed again, so a held `Space`/`Enter` cannot type or commit and a held click cannot activate underneath after the drawer closes. The already-armed pre-Monitor `Ctrl` force hold is the one deliberate exception: physical release tracking stays live while the drawer owns input.
_Avoid_: input freeze, key lock, input reset

**Notice**:
The single transient line at the top right for the failures that lose the player's data or leave the game unable to move; it appears once per failure, lasts a few unpaused seconds, replaces rather than queues, and never consumes input.
_Avoid_: toast, popup, error message

**Silent degradation**:
A failure that changes what the player sees or hears but never what they lose — a missing or undecodable asset, no audio device, a pack warning — logged and deliberately never shown.
_Avoid_: soft failure, handled error

**Defensive failure**:
A failure branch the pack loader's validation makes unreachable, specified anyway because its alternative is a frozen screen: an error log, a Notice that says so, and the menu as the only affordance. The one exception is a jump cycle that never parks only on some state, which the loader cannot see and the runner stops on.
_Avoid_: impossible error, unreachable branch

**Error screen**:
The startup surface that stops play before it starts — for a pack that will not load, the pack path, up to twenty load errors and a pointer at the pack's session log (`<pack-dir>.log`), plus the default-pack hint when no `PACK_DIR` was given; or, when the executable cannot locate itself, the one message `stderr` carries and no log pointer at all. Esc or a click quits.
_Avoid_: crash screen, fatal dialog

### Settings

**Settings file**:
The pack-adjacent `<pack-dir>.settings.ron` holding player preferences — the audio mix (master, music, SFX, mute) and the play group (text speed, auto, fullscreen). Sectioned, unversioned, and one per pack.
_Avoid_: config file, preferences file, options file

**Credential file**:
The user-level `credentials` file holding the player's NanoGPT API key — `%APPDATA%/unmei/credentials` on Windows, `~/.config/unmei/credentials` on Linux. The one sidecar that is not a pack sibling, so a shared pack directory never carries the key; the `NANOGPT_API_KEY` environment variable overrides it. A key in OpenRouter's `sk-or-` format, from the file or the variable, is never sent.
_Avoid_: config file, key file, secrets file

**Text speed**:
The player's reveal pace for say-lines, stored as seconds per character in `play.text_speed`; `0.0` (the default) means no reveal at all.
_Avoid_: typewriter speed, scroll speed

**Auto mode**:
The `play.auto` preference that advances say-lines by itself, 2.0 s after a line is fully revealed; it holds at choices, decision points and scene ends. While it is on, a dim in-play `AUTO` cue shows it.
_Avoid_: autoplay, auto-advance (the cue is named after the setting)

**Decisions group**:
The Settings view group holding the key row, after the audio and play groups.
_Avoid_: key settings, API section

**Key row**:
The row in the Decisions group that owns the player's key state — Not set / Set / Set, not checked / Checking… / Invalid / Invalid, an OpenRouter key / Invalid, rejected by NanoGPT / From environment (which also reads Invalid, an OpenRouter key, when the variable holds one) — and the only place a key can be entered or cleared. Its verdicts are live for the session, never persisted.
_Avoid_: key field, api field

### Authoring

**Authoring profile**:
The optional `author/` folder of a content pack: a style guide, the voices that tell the authoring model how each speaker talks, and the lint rules that judge a say-line. A pack without the folder drafts and checks with no profile at all, and `pack.ron` gains no field for one. The engine reads the profile, so a draft and the check judge a rule the same way.
_Avoid_: style config, prompt config, author settings

**Draft**:
To generate one run's prose lines with the authoring model, offline in the CLI. v1 drafts prose only — never control flow, never commands.
_Avoid_: generate (reserved for decision configs), write, compose

**Lint rule**:
One entry in the authoring profile's rules, of one of five kinds: a length limit, a list of banned words, the speakers a pack allows, the punctuation forms a line may use, or a pattern a line may not match. A `speakers` rule always allows `Narrator`, whatever its `allowed` list holds. A say-line breaks a lint rule. In the check a break is a warning, and in a draft it is a rejection that spends one attempt; a rule the profile sets `in_check: false` shapes drafts only.
_Avoid_: style rule, prose check, linter (in prose; the engine's type that evaluates the rules is `Linter`)

**Speaker match**:
The engine's resolution of a say-line's speaker and of a voice's key to one speaker: an NPC whose `npcs/<id>.ron` `name` equals the text, else the NPC whose id equals it, ignoring case, and otherwise the raw text itself. A key applies to a line when both resolve to the same NPC, or, with no NPC, when the key equals the raw speaker text, ignoring case. The authoring profile is its first user; the stage plugin and speaker style reuse it rather than restating it.
_Avoid_: speaker filter, name resolution

**Preparation failure**:
A staged-validation failure before the candidate is loader-validated — the temporary directory, a transplant source read, the staged read/parse, serialization, or the write. The command stops terminally (exit 1, no retry, no correction, no further attempt, no interactive feedback prompt), distinct from a loader **content rejection**, which is correction material. It governs NPC decision generation; the Scene-drafting path's I/O-as-corrections classification is a separate, still-open policy.
_Avoid_: staging error, validation error (that is the loader's content verdict)

**Terminal mask**:
The author CLI's replacement of every exact occurrence of a non-empty `UNMEI_API_KEY` or `NANOGPT_API_KEY` value with the fixed `[redacted]` marker on stdout/stderr for the whole command — argument/help rendering, final errors, `--list`, previews, dry runs, exhaustion reports, interactive prompts and dependency logging. It is a literal match, not a secret scanner, and it does not touch generated files, provider prompts or correction payloads; a masked preview does not make a pack safe to share.
_Avoid_: redaction filter (implies content awareness), safe-output guarantee

**Voice**:
How one speaker of a content pack talks, held by the authoring profile as a Markdown file or an inline string and sent with every draft. A voice is keyed by its speaker: an NPC's id or display name, ignoring case, or the speaker text itself for a speaker with no NPC. Two keys that name one speaker are the parse rule, and a key no say-line matches is a warning.
_Avoid_: persona, character sheet, tone

**Placeholder asset**:
A decodable PNG or OGG stub that `unmei assets stub` writes for a missing asset reference and marks as a placeholder. Checks report it as an `asset.placeholder` warning, and `unmei bundle` refuses it unless `--allow-placeholders` is passed.
_Avoid_: dummy asset, temp asset, fake asset

### Decisions

**Provider**:
The LLM service Unmei calls: NanoGPT, for both the runtime's Decisions calls and the CLI's authoring. Unmei supports one provider. An endpoint override may point at another compatible service, but Unmei does not support or test that.
_Avoid_: backend, vendor, aggregator (in prose), OpenRouter (the retired provider)

**NPC**:
A non-player character with a structured definition file (identity, action lists, decision configs). The player is not an NPC.
_Avoid_: character (includes the player), actor

**Question type**:
The `type` discriminator on a decision config — `choice` (the default), `noul`, or `score` — which fixes the shape of `criteria` and the landing key the answer produces.
_Avoid_: question kind, mode

**Noul question**:
A decision config answering yes/no; the response's `noul` probability `>= 0.5` lands the script on `<prefix>.true`, else `<prefix>.false`.
_Avoid_: boolean question, yes/no question

**Score question**:
A decision config answering one of an ordered list of two to ten levels; the answer lands the script on `<prefix>.<legend index>`.
_Avoid_: rating, scale question, gauge

**Legend**:
The ordered list of level descriptions of a score question, lowest first; its `0`-based positions are the landing keys.
_Avoid_: scale, buckets

**Action**:
An id in a `choice` config's criteria map — both a Decisions answer and a script branch target.
_Avoid_: response, option, line

**Decision point**:
A `decide <npc>.<question> -> <prefix>` line in a scene: one Decisions call whose answer lands the script on `<prefix>.<landing key>` — an action id, `true`/`false`, or a legend index, depending on the question type.
_Avoid_: choice point (confusable with player choice), decision node

**Landing key**:
The suffix a decision answer appends to the `decide` line's prefix to name the label to jump to — an action id (`choice`), `true`/`false` (`noul`), or a legend index (`score`).
_Avoid_: answer key, result key

**Criterion**:
A description inside a decision config's `criteria` that the decision model judges the state against — an action's in `choice`, a level's in `score`, `true`/`false` in `noul`.
_Avoid_: option description, answer text

**Fallback**:
The landing key used when the Decisions call fails, answers unusably or the model refuses the question — a criterion id (`choice`), `true`/`false` (`noul`), or a legend index (`score`). The engine logs and continues offline.
_Avoid_: fallback action (a bool or index is not an action), default (ambiguous with author default action)

**Decision resolver**:
The injection point through which the runtime asks for a parked question's resolution, with the author fallback already applied — `resolve(...) -> ResolvedDecision`. `DecisionsClient` is its one real implementation; a test implements it locally to drive the app's decision pipeline without a network. It is not a provider abstraction (ADR 0009).
_Avoid_: `DecisionBackend` (a provider-agnostic trait, declined), provider (the resolver is not the vendor), fallback handler (the in-fiction fallback is a config value, not an implementation)

**Model pin**:
The decision model named for an NPC (`npc.model`) and sent as the request's `model`. A successful response's echoed `model` is trusted as provenance only when it matches the pin exactly; otherwise the engine reports the fixed marker `unverified response model`. It names what was requested, never proof of the responding build, and the echoed score legend is never trusted provenance either.
_Avoid_: responding model (unverified), exact model (a mismatch is possible), provider model

### Distribution

**Release version**:
The one SemVer version a beta release ships under — shared by both crates, both executables, the archive names and the release tag. It identifies a release, not a stored format.
_Avoid_: build number, app version, format version

**Player archive**:
The downloadable per-OS archive that holds the player executable with the default pack, a short player README and the license texts. A stranger plays from its extracted folder.
_Avoid_: player zip (Linux ships a tarball), installer

**Game bundle**:
A self-contained desktop folder or archive that `unmei bundle` builds from a content pack (`pack/`), a local `unmei-play` executable and its license texts. Bundled games store player data under the OS user-data directory using `pack.ron`'s `id`.
_Avoid_: game export, standalone exe

**CLI archive**:
The downloadable per-OS archive that holds the author CLI with a short author README, the license texts and a copy of the demo pack.
_Avoid_: CLI zip, toolkit

**Guide**:
The task-oriented pages that walk players, authors and contributors through Unmei and link into the specs without restating them. A reader of a release follows the Guide as it stood at that release's tag.
_Avoid_: wiki, on-ramp, tutorial site

**Format version**:
The version written inside a stored file (a save slot or the read log) that decides whether a build can read it. It changes only when that file's format changes, independently of the release version.
_Avoid_: save version (when meaning the release), release version

### Testing

**Keiko**:
Unmei's end-to-end testing framework: it plays a content pack the way a player does, with no window, and checks what that player perceives.
_Avoid_: test harness, test runner

**Case**:
One `tests/<id>.keiko` file in a content pack: a version line, any declared decision landings, settings, fixtures and faults, then the steps a take applies.
_Avoid_: test case file, script, scenario

**Step**:
One line of a case: a player intent, a raw input, a clock move, a fault control or an assertion.
_Avoid_: command (a DSL term), action (a decision term)

**Take**:
One execution of one case, from its first line to its last, on a throwaway copy of the pack.
_Avoid_: run (a block of say-lines), test run, playthrough (avoided under **Live session**)

**Observation**:
What the player perceives after a step, and the stored data an assertion may read: the surface, the say-line, the choices, the Notice, the staging, the state map, the save slots and the take's failure lines (the `error` and `warn` lines its player logs under `unmei::failure`, not the session log).
_Avoid_: snapshot, view, state dump

**Stepping**:
Applying one step to a case at a time, each command replaying the case from its first line and appending the one step that passed.
_Avoid_: session, interactive mode, REPL

**Exploration**:
Keiko walking every choice option and every landing key of a pack, breadth first, within a step budget, and reporting the parks and scenes it never reached. With `--menus` it is the menu walk instead: every walk key, `Enter` and `Esc` from each focus on each menu surface, breadth first, reporting the controls it never focused.
_Avoid_: fuzzing, random walk, crawl

**Check**:
The pack-wide report `unmei-play <pack-dir> --check` prints: every finding the loader, the check's own rules and the pack's Keiko cases produce, in one fixed order, as text or as one JSON document. It runs no take, opens no window and reads or writes no pack sidecar or credential file. Exit `0` means no error finding, `1` an error finding and `2` a usage error.
_Avoid_: validate (the CLI's write-time validation), lint (flow lint is one rule family the check reports, not the whole report)

**Static check**:
The Bevy-free pack report that `unmei check` prints using the engine's own validation, flow and plugin rules. It shares the check's rule ids and JSON schema, and reports player-only asset decode and layout checks as skipped.
_Avoid_: quick check, partial check, offline lint

**Flow lint**:
The check's static read of a pack's control-flow graph, which is state-blind: every line flows to the next except a `jump` (to its target only) and a `choice` or `decide` (to each of its targets), and both `if` arms, every choice option and every landing key of every decision point count as reachable whatever the state or the decision would be. It reports three warnings — a scene no path from the entry scene reaches, a label in a reachable scene that no path reaches, and a reachable scene no path leaves for the end of its file or another scene — and never fails the check on its own. The Timeline is not a path.
_Avoid_: flow checker, reachability analysis, dead-code scan

**Preview**:
The frames `unmei-play <pack-dir> --preview DIR` writes: one 1280×720 PNG per park a scene or a line meets, or one per fixture state when neither `--scene` nor `--at` names a selector, each drawn by the player's own composition on the software rasterizer and run through Keiko's take engine. `--lang <TAG>` selects one of the pack's language packs or its source language; an invalid, absent or failed tag is a `keiko.case.reference` error that writes no frame. It opens no window, needs no GPU or key, and reads or writes no pack sidecar or credential file. A fixture state the pack cannot reach writes no file and is reported as a `preview.state.unreachable` warning. Exit `0` means every frame was written or only those warnings occurred, `1` a finding or a pack that does not load, and `2` a usage error.
_Avoid_: screenshot, visual regression (no frame is compared with a stored one), render test

**Finding**:
Any problem the loader, the check, the preview or Keiko reports, in one shape: the pack-relative file, the path inside it, one rule id, a severity (`error` or `warning`) and a message. Exploration reports one per problem it finds — a panic, a Notice, a defensive failure, a warning or error log row the pack causes, a park no input can leave, a world that never settles, focus on a control the surface does not draw, or a surface `Esc` cannot back out of — and saves it as a case that reproduces it.
_Avoid_: failure, bug, error (each means something narrower)
