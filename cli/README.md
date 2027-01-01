# unmei

The authoring CLI for [Unmei](https://github.com/SairaDev02/unmei-vn), a visual-novel engine. It
generates the NPC decision configs of a content pack (`unmei author npc`),
drafts scene prose (`unmei author draft`) and drafts language-pack translations
(`unmei author translate`). These commands use an OpenAI-compatible chat
endpoint, [NanoGPT](https://nano-gpt.com)'s by default.
The CLI writes plain `.ron` and `.unmei` files that you can read and edit by
hand.

A content pack is the directory that holds everything one game needs. The
Guide's [pack format overview](https://github.com/SairaDev02/unmei-vn/blob/v0.4.0/docs/guide/format-overview.md) maps its
parts.

## Install

To install the CLI, run:

```sh
cargo install --locked unmei
```

To list the commands, run `unmei --help`. To print the release you are running,
run `unmei --version`.

This route needs a Rust toolchain and works on any platform Cargo supports,
including macOS, which has no archive. The Guide's
[install page](https://github.com/SairaDev02/unmei-vn/blob/v0.4.0/docs/guide/install-the-cli.md) covers the CLI archives for
Windows x64 and Linux x64, which need no Rust toolchain.

## API key

A command that calls the model needs a NanoGPT API key and a configured model
([`docs/author-cli.md` § 4 Provider configuration](https://github.com/SairaDev02/unmei-vn/blob/v0.4.0/docs/author-cli.md#4-provider-configuration)).
Set `UNMEI_API_KEY` (or `NANOGPT_API_KEY` as fallback) in your environment; the
CLI reads the key from the environment only and never sends an OpenRouter key
starting with `sk-or-`. Offline inspection commands such as
`unmei author draft <SCENE_ID> --list`, `unmei author translate --status` and
`--help` need no key
([`docs/author-cli.md` § 1 Command surface](https://github.com/SairaDev02/unmei-vn/blob/v0.4.0/docs/author-cli.md#1-command-surface)).

Select an authoring model with `--model` or `model` in `unmei.author.ron`; there
is no default authoring model. For `unmei author npc --create`, set the NPC's
decision model pin with `--decision-model <MODEL>` or `decision_model` in
`unmei.author.ron`
([`docs/author-cli.md` § 4 Provider configuration](https://github.com/SairaDev02/unmei-vn/blob/v0.4.0/docs/author-cli.md#4-provider-configuration)).

The `.ron` and `.unmei` files that `unmei` writes need no network to read, edit
or play.

## Documentation

The Guide's [home page](https://github.com/SairaDev02/unmei-vn/blob/v0.4.0/docs/guide/README.md) routes authors to the pages
for installing the CLI, writing a first pack and authoring with the CLI.

## License

MIT, as stated in `LICENSE`.

## Library

The package also contains a library beside the binary. The library is an
implementation detail of the binary and makes no stability promise. See the
crate documentation on docs.rs.
