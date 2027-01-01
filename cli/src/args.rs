//! The `unmei author` command-line surface: each subcommand's parsed flags,
//! with the help text the author reads. `unmei::command` runs them.

use std::path::PathBuf;

use clap::{Args, ValueEnum};
use unmei_engine::QuestionType;

/// The `--type` flag's value; maps to the engine's [`QuestionType`].
#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum TypeArg {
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

/// `unmei author npc`'s parsed flags.
#[derive(Args)]
pub struct NpcArgs {
    /// NPC id (filename stem of `npcs/<id>.ron`).
    pub npc_id: String,
    /// Decision config to generate or replace.
    #[arg(long)]
    pub question: String,
    /// Question type: choice | noul | score (default: choice; on replace,
    /// the existing config's type unless overridden).
    #[arg(long = "type", value_enum, value_name = "T")]
    pub question_type: Option<TypeArg>,
    /// Create a new NPC file (identity header + first config).
    #[arg(long)]
    pub create: bool,
    /// Author intent for this config; optional.
    #[arg(long)]
    pub brief: Option<String>,
    /// Read the brief from a file (for long notes).
    #[arg(long)]
    pub brief_file: Option<PathBuf>,
    /// Guided session for one config.
    #[arg(short, long)]
    pub interactive: bool,
    /// Pack root (default: cwd, must contain pack.ron).
    #[arg(long)]
    pub pack: Option<PathBuf>,
    /// Authoring chat model (required unless set in unmei.author.ron).
    #[arg(long)]
    pub model: Option<String>,
    /// Decision model pin written into the new NPC file; only with --create
    /// (default: `decision_model` in unmei.author.ron, else typesafe/jev-1.14).
    #[arg(long, value_name = "MODEL", requires = "create")]
    pub decision_model: Option<String>,
    /// OpenAI-compatible endpoint (default: `https://api.nano-gpt.com/api`).
    #[arg(long)]
    pub base_url: Option<String>,
    /// Print the generated RON; write nothing.
    #[arg(long)]
    pub dry_run: bool,
}

/// `unmei author draft`'s parsed flags.
#[derive(Args)]
pub struct DraftArgs {
    /// Scene id (filename stem of `scenes/<id>.unmei`).
    pub scene_id: String,
    /// The run to address: `start`, a label name, or either with a `#n`
    /// ordinal, exactly as printed by --list.
    #[arg(long, value_name = "ANCHOR", conflicts_with = "list")]
    pub from: Option<String>,
    /// Print every run in the scene and exit; drafts nothing.
    #[arg(long)]
    pub list: bool,
    /// Author intent for this run; optional.
    #[arg(long)]
    pub brief: Option<String>,
    /// Read the brief from a file (for long notes).
    #[arg(long)]
    pub brief_file: Option<PathBuf>,
    /// Guided session for one run: generate, preview, then accept, discard
    /// or regenerate with free-text feedback.
    #[arg(short, long, conflicts_with = "list")]
    pub interactive: bool,
    /// Pack root (default: cwd, must contain pack.ron).
    #[arg(long)]
    pub pack: Option<PathBuf>,
    /// Authoring chat model (required unless set in unmei.author.ron).
    #[arg(long)]
    pub model: Option<String>,
    /// OpenAI-compatible endpoint (default: `https://api.nano-gpt.com/api`).
    #[arg(long)]
    pub base_url: Option<String>,
    /// Print the drafted run; write nothing.
    #[arg(long)]
    pub dry_run: bool,
}

/// `unmei author translate`'s parsed flags.
#[derive(Args)]
pub struct TranslateArgs {
    /// Scene id.
    pub scene_id: Option<String>,
    /// Target language tag.
    #[arg(long, value_name = "TAG")]
    pub lang: Option<String>,
    /// Draft `lang/<TAG>/lang.ron` metadata instead of a scene.
    #[arg(long)]
    pub meta: bool,
    /// Report completeness, missing and stale entries; writes nothing.
    #[arg(long)]
    pub status: bool,
    /// Re-draft every entry in the target.
    #[arg(long)]
    pub all: bool,
    /// Review each drafted entry.
    #[arg(short, long)]
    pub interactive: bool,
    /// Author intent for this translation.
    #[arg(long)]
    pub brief: Option<String>,
    /// Read the brief from a file.
    #[arg(long)]
    pub brief_file: Option<PathBuf>,
    /// Pack root.
    #[arg(long)]
    pub pack: Option<PathBuf>,
    /// Model.
    #[arg(long)]
    pub model: Option<String>,
    /// OpenAI-compatible endpoint.
    #[arg(long)]
    pub base_url: Option<String>,
    /// Print the drafted translations; write nothing.
    #[arg(long)]
    pub dry_run: bool,
}
