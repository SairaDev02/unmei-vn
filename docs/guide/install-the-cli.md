---
title: Install the Unmei authoring CLI
summary: Get the CLI from its archive or with cargo install --locked unmei, set the API key environment variable and give the CLI a model to talk to.
keywords:
  - authoring-cli
  - credentials
  - content-pack
---
# Install the Unmei authoring CLI

This page installs the `unmei` CLI, then gives it an API key and an authoring model. `unmei` generates
NPC decision configs, drafts scene prose and drafts translations for a
[content pack](../../GLOSSARY.md#content--packs) on your disk, validating each output before it writes.

## Before you start

- A terminal.
- For the Cargo route only: a Rust toolchain. The archive route needs no Rust.
- An API key for the chat endpoint. The default endpoint is NanoGPT, and
  [`live-decisions.md` § Get a NanoGPT key](live-decisions.md#get-a-nanogpt-key) shows how to
  get one. Installing the CLI and checking its version need no key.
- The ID of a chat model that the endpoint serves, such as `deepseek/deepseek-v4.1-flash`, which NanoGPT lists as a chat model with structured-output support.

Do the sections that follow in order.

## Two ways to get `unmei`

Choose one route.

- **The CLI archive**: a Windows x64 or Linux x64 download. The authoring CLI (`unmei`) is tested on
  both platforms, while desktop play on Linux is unverified on desktop hardware
  ([`docs/release-certification.md` § Platform support](../release-certification.md#platform-support)).
  1. Download the archive for your platform from [releases](https://github.com/SairaDev02/unmei-vn/releases), for the
     release you are using.
  2. Extract it. There is nothing to install: you run `unmei` from the extracted folder.

  The archive also carries `demo-pack/`, which the Guide's authoring pages use. On Windows the executable is
  unsigned, and the `README` inside the archive covers the warning screens. The Guide's
  [Smart App Control section](troubleshooting.md#smart-app-control) covers the case where Windows
  refuses to start an unsigned program without a prompt.

  When extraction finishes, the extracted folder contains `unmei.exe` (Windows) or `unmei` (Linux)
  beside `demo-pack/`.
- **`cargo install --locked unmei`**: needs a Rust toolchain and works on any platform Cargo
  supports. This is the route for macOS, which has no archive. `unmei-play` is not tested on macOS
  ([`docs/release-certification.md` § Platform support](../release-certification.md#platform-support)).
  Cargo installs no demo pack. To follow the Guide's authoring pages, take `demo-pack/` from either
  CLI archive: the pack is the same in both.

  ```sh
  cargo install --locked unmei
  ```

  When the install finishes, `unmei` is installed in your Cargo bin directory and available on `PATH`.

## Check that it runs

When you run the archive's executable from its folder, type `.\unmei` in PowerShell or `./unmei` in
`sh` where these pages show `unmei`. Neither shell searches the current folder for programs by
default.

Every command also takes `-h` / `--help`. The command surfaces are
[`docs/author-cli.md` § 1 Command surface](../author-cli.md#1-command-surface) (`npc`),
[`docs/author-cli-drafting.md` § 1 Command surface](../author-cli-drafting.md#1-command-surface)
(`draft`) and
[`docs/language-pack-spec.md` § 11 Translation guidance and `unmei author translate`](../language-pack-spec.md#11-translation-guidance-and-unmei-author-translate-a2-a4-l10-l11)
(`translate`).

To check the install, open a terminal in the extracted folder (archive route) or in any folder
(Cargo route) and run `--version`. The command needs no key and prints `unmei` followed by the
installed release version, in the form `unmei <version>`:

```console
$ unmei --version
unmei <version>
```

## Set the API key

The CLI reads the key from the environment only, never from a flag or a file, so a key cannot end up
committed with a pack. `NANOGPT_API_KEY` works too, and `UNMEI_API_KEY` wins when both are set. The
precedence, the exact names and what a missing key does are in
[`docs/author-cli.md` § 4 Provider configuration](../author-cli.md#4-provider-configuration).

The CLI never sends an OpenRouter key, which starts with `sk-or-`. If the key it resolves is an
OpenRouter key, for example because `UNMEI_API_KEY` still holds one from an earlier build, the CLI
stops before any request and names the variable. Set that variable to a NanoGPT key.
`OPENROUTER_API_KEY` is not read.

In the terminal where you run the CLI, set the variable. The variable lasts for that terminal
session only, so set it again in each new terminal before a command that calls the model:

```powershell
$env:UNMEI_API_KEY = "sk-nano-..."
```

```sh
export UNMEI_API_KEY=sk-nano-...
```

To confirm the variable is set in the active terminal session without printing the key, check whether
it is non-empty:

```powershell
[bool]$env:UNMEI_API_KEY
```

```sh
test -n "$UNMEI_API_KEY" && echo set
```

PowerShell prints `True` and `sh` prints `set`.

## Give it a model

There is no default authoring model. `unmei.author.ron` configures the authoring model, which
generates decision configs, drafts scene prose and drafts translations. The decision model, which
answers decision points during play, is pinned per NPC in `npcs/<id>.ron`, and the two are
deliberately separate. See
[`docs/author-cli.md` § 4 Provider configuration](../author-cli.md#4-provider-configuration) and, for
the per-NPC pin,
[`docs/content-format.md` § 4 Decision configs and decision points](../content-format.md#4-decision-configs-and-decision-points).

With neither a key nor a model the CLI stops before any request. On the archive route, running a
model command with no model prints:

```console
$ unmei author npc ace --question greet --pack demo-pack
✖ no authoring model set — pass --model <id> or set `model` in unmei.author.ron; the authoring model must serve OpenAI chat/completions (decision models like typesafe/jev reject that endpoint)
```

Give the CLI an authoring model in either of two ways:

- Pass `--model <MODEL>` on the command.
- Put the model in an optional `unmei.author.ron` at the pack root, the folder that holds
  `pack.ron`, so you do not repeat it:

  ```ron
  // unmei.author.ron — optional, at the pack root
  (
      model: "deepseek/deepseek-v4.1-flash", // required unless --model is passed: there is no default model
  )
  ```

A flag beats the same setting in that file. Both are in
[`docs/author-cli.md` § 4 Provider configuration](../author-cli.md#4-provider-configuration).

When a model is configured, `unmei.author.ron` exists beside `pack.ron` (or you pass `--model <MODEL>`
on each command), and a model command no longer stops with `no authoring model set`.

## Next

- [`write-your-first-pack.md`](write-your-first-pack.md): copy `demo-pack/` and validate an edit.
- [`author-with-the-cli.md`](author-with-the-cli.md): the worked `author npc`, `author draft` and
  `author translate` flows.
- [`format-overview.md`](format-overview.md): what each part of a pack is.

Guide home: [`README.md`](README.md), with the routes for players, authors and contributors.
