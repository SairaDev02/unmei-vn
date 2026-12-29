//! The authoring commands: flag-to-runner resolution, provider setup and the
//! terminal wiring, inside the library so a seam can drive one real command
//! without a process.

use std::path::{Path, PathBuf};

use unmei_engine::{read_pack_text, LoadedPack, QuestionType};

use crate::draft;
use crate::loads;
use crate::provider::{
    ignored_base_url_notice, resolve_provider, AuthorChat, ConfigInput, OpenAiChat, ProviderConfig,
};
use crate::runner::{self, DraftCommand, NpcCommand, Terminal, TranslateCommand};
use crate::target::{CheckedPack, NpcTarget, SceneTarget, TargetError};
use crate::translate::status::status_report;

#[derive(Debug, thiserror::Error)]
pub enum CliError {
    #[error("{0}")]
    Message(String),
    #[error("pack failed to load: {0}")]
    Pack(String),
    #[error("{0}")]
    Draft(#[from] draft::UnknownRun),
    #[error(transparent)]
    Target(#[from] TargetError),
    #[error("{0}")]
    Runner(#[from] runner::RunnerError),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

/// Resolve the pack root: `--pack`, or the cwd, which must contain `pack.ron`.
pub fn resolve_pack_root(pack: Option<PathBuf>) -> Result<PathBuf, CliError> {
    let pack_root = pack.unwrap_or_else(|| std::env::current_dir().unwrap());
    if !pack_root.join("pack.ron").exists() {
        return Err(CliError::Message(format!(
            "no pack.ron in {} — run from a pack root or pass --pack <DIR>",
            pack_root.display()
        )));
    }
    Ok(pack_root)
}

/// Load and validate the pack through the shared engine loader, collapsing its
/// error list into one display string.
pub fn load_pack_or_report(pack_root: &Path) -> Result<LoadedPack, CliError> {
    loads::pack(pack_root).map_err(|errors| {
        CliError::Pack(
            errors
                .iter()
                .map(|e| e.to_string())
                .collect::<Vec<_>>()
                .join("\n"),
        )
    })
}

/// Resolve the optional brief from `--brief` / `--brief-file` (flags shared
/// with the rest of the author CLI). The flag wins when both are given.
pub fn resolve_brief(
    brief: Option<String>,
    brief_file: Option<PathBuf>,
) -> Result<Option<String>, CliError> {
    match (brief, brief_file) {
        (Some(brief), _) => Ok(Some(brief)),
        (None, Some(path)) => Ok(Some(std::fs::read_to_string(&path).map_err(|e| {
            CliError::Message(format!("cannot read --brief-file {path:?}: {e}"))
        })?)),
        (None, None) => Ok(None),
    }
}

/// The async runtime each command runs on; the runner itself never builds one.
fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio runtime builds")
}

/// The real chat client for a resolved provider configuration.
pub fn openai_chat(config: &ProviderConfig) -> OpenAiChat {
    OpenAiChat::new(config.base_url.clone(), config.api_key.clone())
}

/// Resolve the provider, report an ignored pack-file endpoint, and build the
/// command's chat client from the resolved configuration.
fn connect<C: AuthorChat>(
    input: ConfigInput<'_>,
    chat: impl FnOnce(&ProviderConfig) -> C,
    terminal: &mut Terminal<'_>,
) -> Result<(ProviderConfig, C), CliError> {
    let provider = resolve_provider(input).map_err(CliError::Message)?;
    if let Some(notice) = ignored_base_url_notice(&provider) {
        writeln!(terminal.err, "{notice}")?;
    }
    let client = chat(&provider);
    Ok((provider, client))
}

/// `unmei author npc`'s parsed flags.
pub struct NpcArgs {
    pub npc_id: String,
    pub question: String,
    pub question_type: Option<QuestionType>,
    pub create: bool,
    pub brief: Option<String>,
    pub brief_file: Option<PathBuf>,
    pub interactive: bool,
    pub pack: Option<PathBuf>,
    pub model: Option<String>,
    pub decision_model: Option<String>,
    pub base_url: Option<String>,
    pub dry_run: bool,
}

/// `unmei author draft`'s parsed flags.
pub struct DraftArgs {
    pub scene_id: String,
    pub from: Option<String>,
    pub list: bool,
    pub brief: Option<String>,
    pub brief_file: Option<PathBuf>,
    pub interactive: bool,
    pub pack: Option<PathBuf>,
    pub model: Option<String>,
    pub base_url: Option<String>,
    pub dry_run: bool,
}

/// `unmei author translate`'s parsed flags.
pub struct TranslateArgs {
    pub scene_id: Option<String>,
    pub lang: Option<String>,
    pub meta: bool,
    pub status: bool,
    pub all: bool,
    pub interactive: bool,
    pub brief: Option<String>,
    pub brief_file: Option<PathBuf>,
    pub pack: Option<PathBuf>,
    pub model: Option<String>,
    pub base_url: Option<String>,
    pub dry_run: bool,
}

/// `unmei author npc` — one-shot and interactive `-i` generation (author-cli
/// contract §1–§6).
pub fn npc<C: AuthorChat>(
    args: NpcArgs,
    chat: impl FnOnce(&ProviderConfig) -> C,
    terminal: &mut Terminal<'_>,
) -> Result<(), CliError> {
    // Terminal preflight ordering (contract §10): Clap owns the basic mode
    // syntax; the raw filename check precedes pack/brief/provider work, and
    // the copied-key inventory is checked before the brief and the provider.
    let _target = NpcTarget::new(&args.npc_id)?;
    let pack_root = resolve_pack_root(args.pack)?;
    let loaded = load_pack_or_report(&pack_root)?;
    let _checked = CheckedPack::new(&loaded.pack)?;

    let brief = resolve_brief(args.brief, args.brief_file)?;
    let (provider, client) = connect(
        ConfigInput {
            pack_root: &pack_root,
            model: args.model.as_deref(),
            base_url: args.base_url.as_deref(),
            decision_model: args.decision_model.as_deref(),
            create: args.create,
        },
        chat,
        terminal,
    )?;

    // §1: --type wins; on replace, inherit unless overridden.
    let question_type = match args.question_type {
        Some(flag) => flag,
        None => loaded
            .pack
            .npcs
            .get(&args.npc_id)
            .and_then(|npc| npc.decisions.get(&args.question))
            .map(|config| config.question_type)
            .unwrap_or_default(),
    };

    let command = NpcCommand {
        pack: &loaded.pack,
        pack_root: &pack_root,
        npc_id: &args.npc_id,
        question: &args.question,
        question_type,
        create: args.create,
        brief: brief.as_deref(),
        interactive: args.interactive,
        dry_run: args.dry_run,
        client: &client,
        model: &provider.model,
        decision_pin: provider.decision_pin.as_deref(),
    };
    runtime().block_on(runner::run_npc(command, terminal))?;
    Ok(())
}

/// `unmei author draft` — one-shot and interactive `-i` drafting (drafting
/// contract §1–§7).
pub fn draft<C: AuthorChat>(
    args: DraftArgs,
    chat: impl FnOnce(&ProviderConfig) -> C,
    terminal: &mut Terminal<'_>,
) -> Result<(), CliError> {
    if args.list == args.from.is_some() {
        return Err(CliError::Message(
            "give exactly one of --list (show the scene's runs) or --from <ANCHOR> (address one run)"
                .into(),
        ));
    }

    // Terminal preflight ordering (contract §10): the raw filename check comes
    // before pack/brief/provider work; the copied-key inventory and exact Scene
    // membership come straight after loading, before the brief is read.
    let raw_target = SceneTarget::new(&args.scene_id)?;
    let pack_root = resolve_pack_root(args.pack)?;
    let loaded = load_pack_or_report(&pack_root)?;
    let checked = CheckedPack::new(&loaded.pack)?;
    let target = checked.require_scene(raw_target.id())?.clone();

    let scene = loaded
        .pack
        .scenes
        .get(&args.scene_id)
        .expect("membership was checked above");

    let runs = draft::runs(scene);

    if args.list {
        write!(
            terminal.out,
            "{}",
            crate::printable(&draft::render_list(&runs))
        )?;
        terminal.out.flush()?;
        // N26: the pack-wide note goes to stderr; stdout stays the run list.
        runner::write_missing_pin_notes(&loaded.pack, terminal.err)?;
        terminal.err.flush()?;
        return Ok(());
    }

    let address = args.from.expect("--from is set when --list is absent");
    let run = draft::resolve(&runs, &args.scene_id, &address)?.clone();

    // An empty `--brief`/`--brief-file` is no brief at all. The `-i` session
    // collects one from the author before its first regeneration when none is
    // given.
    let brief = resolve_brief(args.brief, args.brief_file)?.filter(|b| !b.trim().is_empty());

    let (provider, client) = connect(
        ConfigInput {
            pack_root: &pack_root,
            model: args.model.as_deref(),
            base_url: args.base_url.as_deref(),
            decision_model: None,
            create: false,
        },
        chat,
        terminal,
    )?;

    // The original bytes: the splice replaces only the run region, so every
    // line outside it survives byte-for-byte. The path is the checked target's
    // fixed `scenes/<id>.unmei` construction, never a raw string join.
    let scene_path = target.path_in(&pack_root);
    let scene_text = read_pack_text(&scene_path)?;

    let allowed = draft::allowed_speakers(scene, &loaded.pack);

    let command = DraftCommand {
        pack: &loaded.pack,
        pack_root: &pack_root,
        scene_id: &args.scene_id,
        run: &run,
        scene_text: &scene_text,
        scene_path: &scene_path,
        allowed_speakers: &allowed,
        brief: brief.as_deref(),
        interactive: args.interactive,
        dry_run: args.dry_run,
        client: &client,
        model: &provider.model,
    };
    runtime().block_on(runner::run_draft(command, terminal))?;
    Ok(())
}

/// `unmei author translate` — the status report and drafting for a scene or
/// the pack's metadata.
pub fn translate<C: AuthorChat>(
    args: TranslateArgs,
    chat: impl FnOnce(&ProviderConfig) -> C,
    terminal: &mut Terminal<'_>,
) -> Result<(), CliError> {
    if args.status {
        if args.scene_id.is_some()
            || args.meta
            || args.all
            || args.interactive
            || args.brief.is_some()
            || args.brief_file.is_some()
            || args.model.is_some()
            || args.base_url.is_some()
            || args.dry_run
        {
            return Err(CliError::Message(
                "--status takes only --lang <TAG> and --pack <DIR>".into(),
            ));
        }
        let pack_root = resolve_pack_root(args.pack)?;
        let loaded = load_pack_or_report(&pack_root)?;
        let report = status_report(&loaded, args.lang.as_deref()).map_err(CliError::Message)?;
        write!(terminal.out, "{}", crate::printable(&report))?;
        return Ok(());
    }
    if args.scene_id.is_some() == args.meta {
        return Err(CliError::Message(
            "give exactly one of a scene id or --meta (or --status)".into(),
        ));
    }
    let tag = args
        .lang
        .ok_or_else(|| CliError::Message("translation drafting needs --lang <TAG>".into()))?;
    if unmei_engine::lang::LanguageTag::parse(&tag).is_none() {
        return Err(CliError::Message(unmei_engine::lang::invalid_tag_message(
            &tag,
        )));
    }
    let raw_target = match &args.scene_id {
        Some(id) => Some(SceneTarget::new(id)?),
        None => None,
    };
    let pack_root = resolve_pack_root(args.pack)?;
    let loaded = load_pack_or_report(&pack_root)?;
    let checked = CheckedPack::new(&loaded.pack)?;
    if let Some(raw) = &raw_target {
        checked.require_scene(raw.id())?;
    }
    if loaded.pack.manifest.language == tag {
        return Err(CliError::Message(format!(
            "language folder `{tag}` equals pack.ron's source language"
        )));
    }
    let profile_outcome = unmei_engine::author::load(&pack_root, Some(&loaded.pack));
    if !profile_outcome.findings().is_empty() {
        for finding in profile_outcome.findings() {
            writeln!(terminal.err, "{}", finding.text_line())?;
        }
        return Err(CliError::Runner(runner::RunnerError::DraftProfile));
    }
    let profile = profile_outcome.profile().cloned();
    let brief = resolve_brief(args.brief, args.brief_file)?.filter(|b| !b.trim().is_empty());
    let (provider, client) = connect(
        ConfigInput {
            pack_root: &pack_root,
            model: args.model.as_deref(),
            base_url: args.base_url.as_deref(),
            decision_model: None,
            create: false,
        },
        chat,
        terminal,
    )?;
    let command = TranslateCommand {
        pack: &loaded.pack,
        pack_root: &pack_root,
        profile: profile.as_ref(),
        tag: &tag,
        scene_id: args.scene_id.as_deref(),
        all: args.all,
        brief: brief.as_deref(),
        interactive: args.interactive,
        dry_run: args.dry_run,
        client: &client,
        model: &provider.model,
    };
    runtime().block_on(runner::run_translate(command, terminal))?;
    Ok(())
}

#[cfg(test)]
mod tests;
