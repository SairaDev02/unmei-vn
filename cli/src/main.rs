//! The `unmei` binary: the authoring CLI for Unmei content packs.
//!
//! `unmei author npc <NPC_ID> --question <QID>` generates or replaces one NPC
//! decision config through an OpenAI-compatible chat endpoint, NanoGPT's by
//! default (`https://api.nano-gpt.com/api`; example authoring model
//! `deepseek/deepseek-v4.1-flash`). It validates
//! the config against the whole content pack, then writes it, or prints it
//! with `--dry-run`. Scene text, state and other NPCs stay untouched.
//!
//! `unmei author draft <SCENE_ID>` drafts one run of prose in an existing
//! scene. A run is a block of consecutive say-lines (`Speaker: text` lines),
//! and `--list` prints the runs of the scene.
//!
//! Authoring is offline in one sense: it happens in this tool, never while the
//! game runs. A command that calls the model still reaches the chat endpoint
//! over the network. The repository's `docs/author-cli.md` § 1 Command surface
//! and `docs/author-cli-drafting.md` § 1 Command surface own the full command
//! surface.

use std::io::Write;
use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};
use unmei::command::{self, CliError, DraftArgs, NpcArgs, TranslateArgs};
use unmei::runner::Terminal;
use unmei_engine::QuestionType;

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
    Npc {
        /// NPC id (filename stem of npcs/<id>.ron).
        npc_id: String,
        /// Decision config to generate or replace.
        #[arg(long)]
        question: String,
        /// Question type: choice | noul | score (default: choice; on replace,
        /// the existing config's type unless overridden).
        #[arg(long = "type", value_enum, value_name = "T")]
        question_type: Option<TypeArg>,
        /// Create a new NPC file (identity header + first config).
        #[arg(long)]
        create: bool,
        /// Author intent for this config; optional.
        #[arg(long)]
        brief: Option<String>,
        /// Read the brief from a file (for long notes).
        #[arg(long)]
        brief_file: Option<PathBuf>,
        /// Guided session for one config.
        #[arg(short, long)]
        interactive: bool,
        /// Pack root (default: cwd, must contain pack.ron).
        #[arg(long)]
        pack: Option<PathBuf>,
        /// Authoring chat model (required unless set in unmei.author.ron).
        #[arg(long)]
        model: Option<String>,
        /// Decision model pin written into the new NPC file; only with --create
        /// (default: `decision_model` in unmei.author.ron, else typesafe/jev-1.14).
        #[arg(long, value_name = "MODEL", requires = "create")]
        decision_model: Option<String>,
        /// OpenAI-compatible endpoint (default: https://api.nano-gpt.com/api).
        #[arg(long)]
        base_url: Option<String>,
        /// Print the generated RON; write nothing.
        #[arg(long)]
        dry_run: bool,
    },
    /// Draft one run of prose in an existing scene (`--list` to see the runs).
    Draft {
        /// Scene id (filename stem of scenes/<id>.unmei).
        scene_id: String,
        /// The run to address: `start`, a label name, or either with a `#n`
        /// ordinal, exactly as printed by --list.
        #[arg(long, value_name = "ANCHOR", conflicts_with = "list")]
        from: Option<String>,
        /// Print every run in the scene and exit; drafts nothing.
        #[arg(long)]
        list: bool,
        /// Author intent for this run; optional.
        #[arg(long)]
        brief: Option<String>,
        /// Read the brief from a file (for long notes).
        #[arg(long)]
        brief_file: Option<PathBuf>,
        /// Guided session for one run: generate, preview, then accept, discard
        /// or regenerate with free-text feedback.
        #[arg(short, long, conflicts_with = "list")]
        interactive: bool,
        /// Pack root (default: cwd, must contain pack.ron).
        #[arg(long)]
        pack: Option<PathBuf>,
        /// Authoring chat model (required unless set in unmei.author.ron).
        #[arg(long)]
        model: Option<String>,
        /// OpenAI-compatible endpoint (default: https://api.nano-gpt.com/api).
        #[arg(long)]
        base_url: Option<String>,
        /// Print the drafted run; write nothing.
        #[arg(long)]
        dry_run: bool,
    },
    /// Draft translations for a scene or pack metadata.
    Translate {
        /// Scene id.
        scene_id: Option<String>,
        /// Target language tag.
        #[arg(long, value_name = "TAG")]
        lang: Option<String>,
        /// Draft lang/<TAG>/lang.ron metadata instead of a scene.
        #[arg(long)]
        meta: bool,
        /// Report completeness, missing and stale entries; writes nothing.
        #[arg(long)]
        status: bool,
        /// Re-draft every entry in the target.
        #[arg(long)]
        all: bool,
        /// Review each drafted entry.
        #[arg(short, long)]
        interactive: bool,
        /// Author intent for this translation.
        #[arg(long)]
        brief: Option<String>,
        /// Read the brief from a file.
        #[arg(long)]
        brief_file: Option<PathBuf>,
        /// Pack root.
        #[arg(long)]
        pack: Option<PathBuf>,
        /// Model.
        #[arg(long)]
        model: Option<String>,
        /// OpenAI-compatible endpoint.
        #[arg(long)]
        base_url: Option<String>,
        /// Print the drafted translations; write nothing.
        #[arg(long)]
        dry_run: bool,
    },
}

/// The `--type` flag's value; maps to the engine's [`QuestionType`].
#[derive(Clone, Copy, Debug, ValueEnum)]
enum TypeArg {
    Choice,
    Noul,
    Score,
}

impl From<TypeArg> for QuestionType {
    fn from(value: TypeArg) -> Self {
        match value {
            TypeArg::Choice => QuestionType::Choice,
            TypeArg::Noul => QuestionType::Noul,
            TypeArg::Score => QuestionType::Score,
        }
    }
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
            AuthorCommand::Npc {
                npc_id,
                question,
                question_type,
                create,
                brief,
                brief_file,
                interactive,
                pack,
                model,
                decision_model,
                base_url,
                dry_run,
            } => {
                let args = NpcArgs {
                    npc_id,
                    question,
                    question_type: question_type.map(QuestionType::from),
                    create,
                    brief,
                    brief_file,
                    interactive,
                    pack,
                    model,
                    decision_model,
                    base_url,
                    dry_run,
                };
                run_with_terminal(
                    |terminal| command::npc(args, command::openai_chat, terminal),
                    &stdout,
                    &stderr,
                )
            }
            AuthorCommand::Draft {
                scene_id,
                from,
                list,
                brief,
                brief_file,
                interactive,
                pack,
                model,
                base_url,
                dry_run,
            } => {
                let args = DraftArgs {
                    scene_id,
                    from,
                    list,
                    brief,
                    brief_file,
                    interactive,
                    pack,
                    model,
                    base_url,
                    dry_run,
                };
                run_with_terminal(
                    |terminal| command::draft(args, command::openai_chat, terminal),
                    &stdout,
                    &stderr,
                )
            }
            AuthorCommand::Translate {
                scene_id,
                lang,
                meta,
                status,
                all,
                interactive,
                brief,
                brief_file,
                pack,
                model,
                base_url,
                dry_run,
            } => {
                let args = TranslateArgs {
                    scene_id,
                    lang,
                    meta,
                    status,
                    all,
                    interactive,
                    brief,
                    brief_file,
                    pack,
                    model,
                    base_url,
                    dry_run,
                };
                run_with_terminal(
                    |terminal| command::translate(args, command::openai_chat, terminal),
                    &stdout,
                    &stderr,
                )
            }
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
