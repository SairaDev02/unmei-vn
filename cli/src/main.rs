//! The `unmei` binary: the authoring CLI for Unmei content packs.
//!
//! `unmei author npc <NPC_ID> --question <QUESTION>` generates or replaces one
//! NPC decision config through an OpenAI-compatible chat endpoint, NanoGPT's by
//! default (`https://api.nano-gpt.com/api`; example authoring model
//! `deepseek/deepseek-v4.1-flash`). It validates
//! the config against the whole content pack, then writes it, or prints it
//! with `--dry-run`. Scene text, state and other NPCs stay untouched.
//!
//! `unmei author draft <SCENE_ID>` drafts one run of prose in an existing
//! scene. A run is a block of consecutive say-lines (`Speaker: text` lines),
//! and `--list` prints the runs of the scene.
//!
//! `unmei author translate` drafts missing entries for a language pack under
//! `lang/<tag>/` (`<SCENE_ID> --lang <TAG>`, `--meta --lang <TAG>`, or
//! `--status --lang <TAG>`).
//!
//! Authoring is offline in one sense: it happens in this tool, never while the
//! game runs. A command that calls the model still reaches the chat endpoint
//! over the network. The repository's `docs/author-cli.md` § 1 Command surface,
//! `docs/author-cli-drafting.md` § 1 Command surface and
//! `docs/language-pack-spec.md` § 11 Authoring CLI own the full command
//! surface.

use std::io::Write;

use clap::{Args, Parser, Subcommand};
use unmei::args::{DraftArgs, NpcArgs, TranslateArgs};
use unmei::command::{self, CliError};
use unmei::runner::Terminal;

mod mask;

#[derive(Parser)]
#[command(name = "unmei", about = "unmei engine authoring CLI", version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Authoring tools: generate an NPC decision config or draft scene prose
    /// with an OpenAI-compatible chat model.
    Author(AuthorArgs),
}

#[derive(Args)]
struct AuthorArgs {
    #[command(subcommand)]
    command: AuthorCommand,
}

#[derive(Subcommand)]
enum AuthorCommand {
    /// Generate or replace one decision config in npcs/<NPC_ID>.ron.
    Npc(NpcArgs),
    /// Draft one run of prose in an existing scene (`--list` to see the runs).
    Draft(DraftArgs),
    /// Draft translations for a scene or pack metadata.
    Translate(TranslateArgs),
}

/// Build the command's terminal from the masked streams and one runtime-free
/// stdin reader, run the command and flush both streams before its result is
/// reported, so a held mask suffix survives the command boundary.
fn run_with_terminal(
    command: impl FnOnce(&mut Terminal<'_>) -> Result<(), CliError>,
    stdout: &mask::MaskedStream<std::io::Stdout>,
    stderr: &mask::MaskedStream<std::io::Stderr>,
) -> Result<(), CliError> {
    let stdin = std::io::stdin();
    let mut input = stdin.lock();
    let mut out = stdout.clone();
    let mut err = stderr.clone();
    let mut terminal = Terminal {
        input: &mut input,
        out: &mut out,
        err: &mut err,
    };
    let result = command(&mut terminal);
    out.flush()?;
    err.flush()?;
    result
}

fn main() {
    // Snapshot both recognized credential values before argument parsing,
    // logging or provider resolution can render anything (ADR 0014).
    let mask = mask::Mask::from_env();
    let stdout = mask::masked_stream(&mask, std::io::stdout());
    let stderr = mask::masked_stream(&mask, std::io::stderr());
    mask::init_logging(&stderr);
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(err) => render_parse_error(err, &mask, &stdout, &stderr),
    };
    let result = match cli.command {
        Command::Author(args) => match args.command {
            AuthorCommand::Npc(args) => run_with_terminal(
                |terminal| command::npc(args, command::openai_chat, terminal),
                &stdout,
                &stderr,
            ),
            AuthorCommand::Draft(args) => run_with_terminal(
                |terminal| command::draft(args, command::openai_chat, terminal),
                &stdout,
                &stderr,
            ),
            AuthorCommand::Translate(args) => run_with_terminal(
                |terminal| command::translate(args, command::openai_chat, terminal),
                &stdout,
                &stderr,
            ),
        },
    };
    if let Err(err) = result {
        let mut writer = stderr.clone();
        let _ = writeln!(writer, "✖ {err}");
        drop(writer);
        let _ = stdout.finish();
        let _ = stderr.finish();
        std::process::exit(1);
    }
    let _ = stdout.finish();
    let _ = stderr.finish();
}

/// Argument/setup rendering is outside the runner's [`Terminal`]. With any
/// recognized value configured, a Clap error or help renders through the mask in
/// plain form; with none, nothing can leak, so Clap keeps its own rendering.
fn render_parse_error(
    err: clap::Error,
    mask: &mask::Mask,
    stdout: &mask::MaskedStream<std::io::Stdout>,
    stderr: &mask::MaskedStream<std::io::Stderr>,
) -> ! {
    if mask.is_empty() {
        let _ = err.print();
    } else if err.use_stderr() {
        let mut writer = stderr.clone();
        let _ = writer.write_all(err.render().to_string().as_bytes());
    } else {
        let mut writer = stdout.clone();
        let _ = writer.write_all(err.render().to_string().as_bytes());
    }
    let _ = stdout.finish();
    let _ = stderr.finish();
    std::process::exit(err.exit_code());
}
