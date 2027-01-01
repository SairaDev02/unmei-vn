---
title: Use the authoring CLI
summary: List a scene's runs, draft prose into one run, generate or replace a decision config, preview each with a dry run and go interactive with unmei author.
keywords:
  - authoring-cli
  - dialogue-dsl
  - pack-validation
  - credentials
---
# Use the authoring CLI

These flows use `unmei author` to list the runs in a scene, draft prose into one run, generate or
replace one NPC decision config and check or draft language-pack translations. They also show what
the CLI prints when the key or the model is missing and when the model's answer is rejected.

## Before you start

- Install `unmei` as in [`install-the-cli.md`](install-the-cli.md) and open a terminal in the folder
  that holds `unmei` and `demo-pack/`, the pack these flows use. On the archive route, type
  `.\unmei` in PowerShell or `./unmei` in `sh` where a command shows `unmei`
  ([`install-the-cli.md` § Check that it runs](install-the-cli.md#check-that-it-runs)).
- To run a command that calls the model, set an API key and give the CLI a model, as in
  [`install-the-cli.md` § Set the API key](install-the-cli.md#set-the-api-key) and
  [`install-the-cli.md` § Give it a model](install-the-cli.md#give-it-a-model). `--list` and
  `translate --status` need neither. The `npc`, `draft` and `translate` commands call the model even
  with `--dry-run`. The model provider is the endpoint set by `--base-url`, and the default is
  NanoGPT ([`docs/author-cli.md` § 4 Provider configuration](../author-cli.md#4-provider-configuration)).
- Use a pack you can restore. A command without `--dry-run` writes into the pack, and the CLI keeps no
  backup files. Copy `demo-pack` first
  ([`write-your-first-pack.md` § 1 Copy the demo pack](write-your-first-pack.md#1-copy-the-demo-pack)),
  or keep the pack under git. The examples keep the name `demo-pack`, so replace it with your copy's
  name.

## What the three subcommands do

`unmei author` has three subcommands:

- `unmei author npc` produces one decision config: the block in an NPC file that defines one
  question that the NPC's decision model answers
  ([`docs/content-format.md` § 4 Decision configs and decision points](../content-format.md#4-decision-configs-and-decision-points)).
- `unmei author draft` produces one run of scene prose. A *say-line* is a line of the form
  `Speaker: text`, and a *run* is a maximal contiguous block of say-lines. Any line that is not a
  say-line, such as a command or a `label`, ends a run
  ([`docs/author-cli-drafting.md` § 2](../author-cli-drafting.md#2-generation-unit-and-write-surface)).
- `unmei author translate` checks translation status with `--status` or drafts scene
  (`lang/<tag>/scenes/<id>.ron`) and metadata (`lang/<tag>/lang.ron`) translations for a
  [language pack](../../GLOSSARY.md#content--packs)
  ([`docs/language-pack-spec.md` § 11 Translation guidance and `unmei author translate`](../language-pack-spec.md#11-translation-guidance-and-unmei-author-translate-a2-a4-l10-l11)).

Each subcommand produces a candidate, validates it, previews it and then writes it. The command
surfaces are
[`docs/author-cli.md` § 1 Command surface](../author-cli.md#1-command-surface),
[`docs/author-cli-drafting.md` § 1 Command surface](../author-cli-drafting.md#1-command-surface) and
[`docs/language-pack-spec.md` § 11 Translation guidance and `unmei author translate`](../language-pack-spec.md#11-translation-guidance-and-unmei-author-translate-a2-a4-l10-l11).

Each subcommand writes one unit and nothing else: one question's config in `npcs/<id>.ron`, one
run's say-lines in `scenes/<id>.unmei` or one file under `lang/<tag>/`. When translating a new
language, `translate` also creates a minimal `lang/<tag>/lang.ron`. Before writing, `npc` and `draft`
validate the whole pack through the pack loader. `translate` validates RON structure, `{var}`
placeholders, copy-key rules and any per-language lint rules
([`docs/author-cli.md` § 2](../author-cli.md#2-generation-unit-and-write-surface),
[`docs/author-cli.md` § 3 Validation gate](../author-cli.md#3-validation-gate-before-any-write),
[`docs/author-cli-drafting.md` § 4](../author-cli-drafting.md#4-validation-gate-before-any-write),
[`docs/language-pack-spec.md` § 11](../language-pack-spec.md#11-translation-guidance-and-unmei-author-translate-a2-a4-l10-l11)).

## List the runs in a scene

Each line of `--list` output shows a run's handle, its line span (`L7`, or `L7-L10` for a run over
several lines) and its first say-line, in scene order. The handle is what `--from` takes: `start` or
a label name, each with an optional `#n` ordinal when a scene has several runs under one name (`#2`
for the second)
([`docs/author-cli-drafting.md` § 2](../author-cli-drafting.md#2-generation-unit-and-write-surface)).

To see the runs of a scene and the handle of each, run `--list`. It makes no network call, needs no
key or model and writes nothing:

```console
$ unmei author draft reunion --list --pack demo-pack
  start       L7     Narrator: The gate again, hours later. She's still there.
  reply.warm  L14    Ace: You came back! I... hoped you would.
  reply.cold  L19    Ace: Oh. It's you.
  reply.none  L24    Narrator: Ace watches you approach, unreadable.
```

## Draft prose into one run

To draft a run, pick its handle from
[List the runs in a scene](#list-the-runs-in-a-scene), then follow these steps in order.

1. Preview the draft with `--dry-run`. The command calls the model even with `--dry-run`. It sends
   the whole target scene, every NPC file, `pack.glossary.md` when present, the `state.ron` key
   vocabulary with current values and your `--brief` to the model provider. When an `author/`
   authoring profile is present (as in `demo-pack`), it also sends the style guide, voices with
   samples and applicable lint rules. With the default NanoGPT endpoint, NanoGPT bills the request to
   your NanoGPT account. Another endpoint bills by its own terms
   ([`docs/author-cli-drafting.md` § 3 Context assembly](../author-cli-drafting.md#3-context-assembly-what-the-model-sees)).

   ```sh
   unmei author draft reunion --from reply.warm --brief "Ace is guarded but pleased the player came back." --pack demo-pack --model deepseek/deepseek-v4.1-flash --dry-run
   ```

   The CLI prints the drafted lines and writes nothing. If validation rejects the draft, see
   [When the model's answer is rejected](#when-the-models-answer-is-rejected).

2. Write the run. Two warnings apply before you run the command. It calls the model again, so it
   sends the same data and incurs the cost again. It also replaces the say-lines of the run in
   `scenes/reunion.unmei`, including any hand edits and `#` comments inside the run, while every
   line outside the run stays byte for byte as it was
   ([`docs/author-cli-drafting.md` § 6 Regeneration policy](../author-cli-drafting.md#6-regeneration-policy)).
   Run the command from step 1 without `--dry-run`.

   When the draft passes validation and writes, the CLI prints a validation summary ending with
   `Wrote scenes/reunion.unmei`.

### Interactive drafting and rules

Optionally, add `-i` to the command from step 1 (without `--dry-run`) for a guided session. The
session previews the draft, takes free-text feedback and asks for a new draft until you `accept` or
`discard`. `accept` writes the run, so the warnings in step 2 apply. `discard` writes nothing.

For what the model may emit (say-lines only, no control flow, known speakers), what a re-draft
replaces and how retries work, see
[`docs/author-cli-drafting.md` § 2](../author-cli-drafting.md#2-generation-unit-and-write-surface),
[§ 4](../author-cli-drafting.md#4-validation-gate-before-any-write),
[§ 5](../author-cli-drafting.md#5-failure-retry-and-editing-ux),
[§ 6](../author-cli-drafting.md#6-regeneration-policy) and
[§ 7 Provider and model output](../author-cli-drafting.md#7-provider-and-model-output).

## Generate or replace a decision config

To generate a config for one question of an NPC, or to replace it, follow these steps in order.

1. Preview the config with `--dry-run`. The command calls the model even with `--dry-run`. It sends
   your `--brief`, `pack.glossary.md` when present, the `state.ron` key vocabulary and, when you
   replace a config, the existing config for that question to the model provider. With the default
   NanoGPT endpoint, NanoGPT bills the request to your NanoGPT account. Another endpoint bills by
   its own terms
   ([`docs/author-cli.md` § 6 Prompt inputs](../author-cli.md#6-prompt-inputs-what-the-model-sees)).

   ```sh
   unmei author npc ace --question greet --pack demo-pack --model deepseek/deepseek-v4.1-flash --dry-run
   ```

   The CLI prints the generated RON and writes nothing.

2. Write the config. Two warnings apply before you run the command. It calls the model again, so it
   sends the same data and incurs the cost again. It also adds or replaces only
   `decisions["greet"]` in `npcs/ace.ron`: a `greet` config that already exists is replaced, and the
   rest of the file, comments included, stays as it was
   ([`docs/author-cli.md` § 1 Command surface](../author-cli.md#1-command-surface)).
   If the edited file would not read back as the old one with only that config changed, the
   command stops with an error and writes nothing. Run the command from step 1 without `--dry-run`.

   When the config passes validation and writes, the CLI prints a validation summary ending with
   `Wrote npcs/ace.ron`.

### Decision config options and rules

Optionally, add these options to the command from step 1 (without `--dry-run` when writing):

- `--create` starts a new NPC file. It stops with an error when the file already exists.
- `--type choice|noul|score` picks the question type. The default is `choice`, and a replaced config
  keeps its existing type unless you pass `--type`.
- `--brief` and `--brief-file` carry your intent, the second one from a file.
- `-i` runs the guided session. It previews the config, takes free-text feedback and regenerates
  until you `accept` or `discard`. `accept` writes the config, so the warnings in step 2
  apply. `discard` writes nothing.

For the write unit, the shape of each question type and the fallback and label-closure checks, see
[`docs/author-cli.md` § 2](../author-cli.md#2-generation-unit-and-write-surface) and
[`docs/author-cli.md` § 3](../author-cli.md#3-validation-gate-before-any-write). A full worked run is
[`docs/author-cli.md` § 7 Worked example](../author-cli.md#7-worked-example).

## Check or draft translations

To inspect language packs or draft translations for a scene or pack metadata, follow these steps in
order.

1. Check translation status with `--status`. It makes no network call, needs no key or model and
   writes nothing. On a pack with no `lang/` folder, such as `demo-pack`, it prints:

   ```console
   $ unmei author translate --status --pack demo-pack
   No language packs.
   ```

   On a pack with `lang/<tag>/` folders, it reports per-language completeness, missing entries and
   stale entries. Pass `--lang <TAG>` to limit the report to one language.

2. Preview drafted translations with `--dry-run`. The command calls the model even with `--dry-run`.
   It sends the target scene's source lines (or pack metadata with `--meta`) and `pack.glossary.md`
   when present to the model provider. When an `author/` profile is present, it also sends the style
   guide, voices and any `translations.<tag>` guidance, glossary and rules. With the default NanoGPT
   endpoint, NanoGPT bills the request to your NanoGPT account. Another endpoint bills by its own
   terms
   ([`docs/language-pack-spec.md` § 11 Translation guidance and `unmei author translate`](../language-pack-spec.md#11-translation-guidance-and-unmei-author-translate-a2-a4-l10-l11)).

   ```sh
   unmei author translate reunion --lang ja --pack demo-pack --model deepseek/deepseek-v4.1-flash --dry-run
   ```

   By default, the command drafts missing and stale entries only. Pass `--all` to re-draft every
   entry in the target, or replace the scene id with `--meta` to draft `lang/ja/lang.ron`. The CLI
   prints `--dry-run: nothing written`.

3. Write the translation. Two warnings apply before you run the command. It calls the model again,
   so it sends the same data and incurs the cost again. It also writes `lang/ja/scenes/reunion.ron`
   atomically (creating a minimal `lang/ja/lang.ron` when `ja` is a new language), or
   `lang/ja/lang.ron` when you pass `--meta`. Run the command from step 2 without `--dry-run`.

   When the translations pass validation and write, the CLI prints a summary ending with
   `Wrote lang/ja/scenes/reunion.ron` (or `Wrote lang/ja/lang.ron` for `--meta`).

### Interactive translation review and rules

Optionally, add `-i` to the command from step 2 (without `--dry-run`) to review each drafted entry
in order with `accept`, `discard`, free-text feedback or `accept-rest`. Accepted entries write under
the warnings in step 3. `discard` writes nothing. For the full `lang/<tag>/` format and translation
rules, see [`docs/language-pack-format.md` § 9 Authoring translations](../language-pack-format.md#9-authoring-translations).

## When the key or the model is missing

A key or a model that is not set is an environment or settings problem, not a problem in the pack.
The CLI stops before it opens a connection and prints what to set.

If no model is set, pass `--model <MODEL>` or set `model` in `unmei.author.ron`:

```console
$ unmei author npc ace --question greet --pack demo-pack
✖ no authoring model set — pass --model <id> or set `model` in unmei.author.ron; the authoring model must serve OpenAI chat/completions (decision models like typesafe/jev reject that endpoint)
```

If no key is set, export `UNMEI_API_KEY` or `NANOGPT_API_KEY`. The CLI accepts a key only from the
environment, never from a flag or a file:

```console
$ unmei author npc ace --question greet --pack demo-pack --model deepseek/deepseek-v4.1-flash
✖ no authoring API key — export UNMEI_API_KEY (or NANOGPT_API_KEY); keys are environment-only and never accepted from a flag or file
```

[`install-the-cli.md`](install-the-cli.md) explains both settings, and
[`docs/author-cli.md` § 4 Provider configuration](../author-cli.md#4-provider-configuration) holds
their rules.

## When the model's answer is rejected

When a candidate fails validation, the CLI makes at most 3 attempts. Between attempts it feeds the
validation errors back to the model as corrections. If the third attempt still fails, the CLI prints
the best raw output and the errors, and it writes nothing, so the pack is unchanged.

A dry run and an interactive session that ends in `discard` also write nothing. To undo an accepted
write, restore the file with git: the CLI keeps no backups
([`docs/author-cli.md` § 5 Failure, retry, and editing UX](../author-cli.md#5-failure-retry-and-editing-ux),
[`docs/author-cli-drafting.md` § 5](../author-cli-drafting.md#5-failure-retry-and-editing-ux)).

## Next

- [`format-overview.md`](format-overview.md): where each file you are editing fits.
- [`write-your-first-pack.md`](write-your-first-pack.md): a pack to run these flows against.
- [`install-the-cli.md`](install-the-cli.md): the archive, the key and the model.

Guide home: [`README.md`](README.md), with the routes for players, authors and contributors.
