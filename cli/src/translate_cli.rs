use std::io::Write;
use std::path::PathBuf;

use unmei::provider::{ignored_base_url_notice, resolve_provider, ConfigInput, OpenAiChat};
use unmei::runner::{self, Terminal};
use unmei::target::{CheckedPack, SceneTarget};

use crate::{load_pack_or_report, mask, resolve_brief, resolve_pack_root, runtime, CliError};

#[allow(
    clippy::too_many_arguments,
    reason = "the `translate` subcommand's parsed flags, threaded down its one call path"
)]
pub(crate) fn run_author_translate(
    scene_id: Option<String>,
    lang: Option<String>,
    meta: bool,
    status: bool,
    all: bool,
    interactive: bool,
    brief: Option<String>,
    brief_file: Option<PathBuf>,
    pack: Option<PathBuf>,
    model: Option<String>,
    base_url: Option<String>,
    dry_run: bool,
    stdout: &mask::MaskedStream<std::io::Stdout>,
    stderr: &mask::MaskedStream<std::io::Stderr>,
) -> Result<(), CliError> {
    if status {
        if scene_id.is_some()
            || meta
            || all
            || interactive
            || brief.is_some()
            || brief_file.is_some()
            || model.is_some()
            || base_url.is_some()
            || dry_run
        {
            return Err(CliError::Message(
                "--status takes only --lang <TAG> and --pack <DIR>".into(),
            ));
        }
        let pack_root = resolve_pack_root(pack)?;
        let loaded = load_pack_or_report(&pack_root)?;
        let report =
            unmei::translate::status::render_status(&loaded.pack, &pack_root, lang.as_deref())
                .map_err(CliError::Message)?;
        let mut out = stdout.clone();
        write!(out, "{}", unmei::printable(&report))?;
        out.flush()?;
        return Ok(());
    }
    if scene_id.is_some() == meta {
        return Err(CliError::Message(
            "give exactly one of a scene id or --meta (or --status)".into(),
        ));
    }
    let tag =
        lang.ok_or_else(|| CliError::Message("translation drafting needs --lang <TAG>".into()))?;
    if unmei_engine::lang::LanguageTag::parse(&tag).is_none() {
        return Err(CliError::Message(unmei_engine::lang::invalid_tag_message(
            &tag,
        )));
    }
    let raw_target = match &scene_id {
        Some(id) => Some(SceneTarget::new(id)?),
        None => None,
    };
    let pack_root = resolve_pack_root(pack)?;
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
        let mut err = stderr.clone();
        for finding in profile_outcome.findings() {
            writeln!(err, "{}", finding.text_line())?;
        }
        err.flush()?;
        return Err(CliError::Runner(runner::RunnerError::DraftProfile));
    }
    let profile = profile_outcome.profile().cloned();
    let brief = resolve_brief(brief, brief_file)?.filter(|b| !b.trim().is_empty());
    let provider = resolve_provider(ConfigInput {
        pack_root: &pack_root,
        model: model.as_deref(),
        base_url: base_url.as_deref(),
        decision_model: None,
        create: false,
    })
    .map_err(CliError::Message)?;
    if let Some(notice) = ignored_base_url_notice(&provider) {
        writeln!(stderr.clone(), "{notice}")?;
    }
    let client = OpenAiChat::new(provider.base_url.clone(), provider.api_key.clone());
    let command = runner::TranslateCommand {
        pack: &loaded.pack,
        pack_root: &pack_root,
        profile: profile.as_ref(),
        tag: &tag,
        scene_id: scene_id.as_deref(),
        all,
        brief: brief.as_deref(),
        interactive,
        dry_run,
        client: &client,
        model: &provider.model,
    };
    let stdin = std::io::stdin();
    let mut input = stdin.lock();
    let mut out = stdout.clone();
    let mut err = stderr.clone();
    let mut terminal = Terminal {
        input: &mut input,
        out: &mut out,
        err: &mut err,
    };
    let result = runtime().block_on(runner::run_translate(command, &mut terminal));
    out.flush()?;
    err.flush()?;
    result?;
    Ok(())
}
