//! The preview's entry: load the pack, plan the request, probe the rasterizer
//! and run the takes that write its frames into the output folder (spec §9).
//!
//! A preview opens no window, needs no key and writes nothing but its frames: the
//! take engine works in its own sandbox, so no slot, read log, setting or
//! credential file of the user's is written. The pack's own legacy save is read
//! where it sits and copied into that sandbox, so an import inside a take renames
//! the copy.

use std::path::Path;

use unmei_engine::keiko::{rules, Case};
use unmei_engine::{Finding, Location, Pack, StateValue};

use super::{plan, Plan, PreviewRequest};
use crate::check::report;
use crate::failure::PluginFailure;
use crate::keiko::{output, render, take};
use crate::launch::{Format, PreviewArgs};
use crate::states::{Fixture, Outcome};

/// Run the preview. Returns the process exit code: 0 frames written and no
/// error finding, 1 a finding, 2 a usage error, which returns before this runs
/// (spec §8, §12).
///
/// A plugin that fails a rule is dropped whole before the first take (spec §10,
/// rule 24), so the frames show the reference look the player would draw for it.
/// The judgement covers the states this request draws, through the same function
/// the check and the boot use, so the report never disagrees with `--check`.
pub fn run(args: &PreviewArgs, pack_root: &Path, keep: bool, format: Format) -> u8 {
    // §9.3: a pack that fails to load reports its findings and writes no frame.
    let loaded = match unmei_engine::load_pack(pack_root) {
        Ok(loaded) => loaded,
        Err(errors) => return report_findings(errors, format),
    };
    let speakers: Vec<String> = loaded
        .plugin
        .plugin()
        .map(|plugin| plugin.tokens.speakers.keys().cloned().collect())
        .unwrap_or_default();
    let stage_backgrounds: Vec<String> = loaded
        .stage
        .stage()
        .map(|stage| stage.backgrounds.ids().cloned().collect())
        .unwrap_or_default();
    let stage_positions = loaded.stage.stage().is_some();
    let catalog = crate::language::LanguageCatalog {
        source: loaded.pack.manifest.language.clone(),
        languages: loaded.lang.languages().cloned().unwrap_or_default(),
        plugin_copy: loaded
            .plugin
            .plugin()
            .map(|plugin| plugin.manifest.copy.clone())
            .unwrap_or_default(),
    };
    let requested_language = match preview_language(&loaded, args.lang.as_deref()) {
        Ok(language) => language,
        Err(finding) => return report_findings(vec![finding], format),
    };
    let pack = loaded.pack;
    let request = match request(args, requested_language) {
        Ok(request) => request,
        Err(finding) => return report_findings(vec![finding], format),
    };
    let plan = match plan(
        &pack,
        &speakers,
        &stage_backgrounds,
        &request,
        stage_positions,
        &catalog,
    ) {
        Ok(plan) => plan,
        Err(finding) => return report_findings(vec![finding], format),
    };
    // §9.4: with no fallback adapter the preview fails before any frame. One
    // probe covers every take in the slate, so no state is misreported as
    // unreachable on a machine that cannot draw at all.
    if !render::available() {
        return report_findings(
            vec![Finding::new(
                "preview",
                Location::File,
                rules::RENDER_UNAVAILABLE,
                "this machine has no wgpu fallback adapter, so the preview cannot render",
            )],
            format,
        );
    }
    if let Err(error) = std::fs::create_dir_all(&args.dir) {
        eprintln!(
            "unmei-play: cannot create the preview folder {}: {error}",
            args.dir.display()
        );
        return output::FAIL;
    }
    let judged: Vec<Fixture> = match &plan {
        Plan::Slate(fixtures) => fixtures.clone(),
        Plan::One(case) => vec![Fixture {
            name: "case".to_string(),
            outcome: Outcome::Case(case.clone()),
            speaker: None,
            stage_background: None,
            stage_positions: None,
        }],
    };
    let failure = PluginFailure::of(crate::layout::plugin_findings(
        pack_root,
        &pack,
        &loaded.plugin,
        judged,
    ));
    match plan {
        Plan::Slate(fixtures) => slate(
            &pack,
            pack_root,
            args,
            keep,
            fixtures,
            failure.as_ref(),
            format,
        ),
        Plan::One(case) => one(
            &pack,
            pack_root,
            args,
            keep,
            &case,
            failure.as_ref(),
            format,
        ),
    }
}

/// One take for a request that names a line or a scene (spec §9.1). A dropped
/// plugin's findings are errors even when the take itself succeeds: the frames
/// show the reference look, and the point of the report is the plugin.
fn one(
    pack: &Pack,
    pack_root: &Path,
    args: &PreviewArgs,
    keep: bool,
    case: &Case,
    failure: Option<&PluginFailure>,
    format: Format,
) -> u8 {
    let mut findings: Vec<Finding> = failure.map(|f| f.errors()).unwrap_or_default();
    if let Err(finding) = take::run(take_request(
        pack,
        pack_root,
        args,
        keep,
        case,
        1,
        failure.is_some(),
        None,
        None,
        None,
    ))
    .outcome
    {
        findings.push(finding);
    }
    if findings.is_empty() {
        return output::PASS;
    }
    report_findings(findings, format)
}

/// §12's slate: one fresh take per fixture state, and one warning per state the
/// pack cannot reach. A state whose take fails for any other reason keeps the
/// failure an error, so a broken pack, a panic or a missing rasterizer is never
/// reported as a missing state.
fn slate(
    pack: &Pack,
    pack_root: &Path,
    args: &PreviewArgs,
    keep: bool,
    fixtures: Vec<Fixture>,
    failure: Option<&PluginFailure>,
    format: Format,
) -> u8 {
    let mut findings: Vec<Finding> = failure.map(|f| f.errors()).unwrap_or_default();
    let mut session = take::Session::new();
    for (index, fixture) in fixtures.into_iter().enumerate() {
        let Fixture {
            name,
            outcome,
            speaker,
            stage_background,
            stage_positions,
        } = fixture;
        match outcome {
            Outcome::Unreachable(reason) => findings.push(unreachable(&name, &reason)),
            Outcome::Case(case) => {
                let request = take_request(
                    pack,
                    pack_root,
                    args,
                    keep,
                    &case,
                    index + 1,
                    failure.is_some(),
                    speaker,
                    stage_background,
                    stage_positions,
                );
                match session.run(request).outcome {
                    Ok(()) => {}
                    Err(finding) if unreached(&finding) => {
                        findings.push(unreachable(&name, &finding.message));
                    }
                    Err(finding) => findings.push(named(&name, finding)),
                }
            }
        }
    }
    let (errors, _) = report::print(&mut findings, format, "preview");
    if errors > 0 {
        output::FAIL
    } else {
        output::PASS
    }
}

/// One take's request: the case, the pack and the folder the frames land in
/// under their fixed names (spec §9.1).
#[allow(clippy::too_many_arguments)]
fn take_request<'a>(
    pack: &'a Pack,
    pack_root: &'a Path,
    args: &PreviewArgs,
    keep: bool,
    case: &'a Case,
    take_index: usize,
    reference_look: bool,
    sample: Option<crate::states::SpeakerSample>,
    stage_background: Option<crate::states::StageBackgroundSample>,
    stage_positions: Option<crate::states::StagePositionsSample>,
) -> take::TakeRequest<'a> {
    take::TakeRequest {
        case,
        case_file: "preview".to_string(),
        original_pack: pack_root,
        pack,
        take_index,
        keep,
        live: None,
        frames: Some(args.dir.clone()),
        draw: false,
        reference_look,
        layout: false,
        sample,
        stage_background,
        stage_positions,
    }
}

/// The warning §12 reports for a state the pack cannot reach.
fn unreachable(name: &str, reason: &str) -> Finding {
    Finding::warning(
        "preview",
        Location::File,
        rules::PREVIEW_STATE_UNREACHABLE,
        format!("{name}: {reason}"),
    )
}

/// A take's failure, named for the state whose take it was.
fn named(name: &str, mut finding: Finding) -> Finding {
    finding.message = format!("{name}: {}", finding.message);
    finding
}

/// Whether a take failed because a step could not reach its target, which for
/// the slate is a state the pack cannot set up (spec §12).
fn unreached(finding: &Finding) -> bool {
    finding.rule == rules::STEP_NO_TARGET || finding.rule == rules::STEP_DISABLED
}

/// Resolve `--lang` against the loaded pack: `None` renders the source
/// language. A malformed tag, a tag with no `lang/<tag>/` folder, and a folder
/// that failed validation are each one `keiko.case.reference` error naming the
/// tag, so the preview exits 1 before any frame.
fn preview_language(
    loaded: &unmei_engine::LoadedPack,
    requested: Option<&str>,
) -> Result<Option<String>, Finding> {
    let Some(tag) = requested else {
        return Ok(None);
    };
    if !unmei_engine::lang::is_valid_tag(tag) {
        return Err(Finding::new(
            "preview",
            Location::File,
            rules::CASE_REFERENCE,
            format!("--lang: {}", unmei_engine::lang::invalid_tag_message(tag)),
        ));
    }
    let source = &loaded.pack.manifest.language;
    if tag == source {
        return Ok(None);
    }
    if loaded.lang.language(tag).is_some() {
        return Ok(Some(tag.to_string()));
    }
    let prefix = format!("lang/{tag}/");
    let failed = loaded.lang.findings().iter().find(|finding| {
        finding.severity == unmei_engine::finding::Severity::Error
            && finding.file.starts_with(&prefix)
    });
    let message = match failed {
        Some(finding) => format!(
            "--lang `{tag}`: the language pack failed validation: {}",
            finding.message
        ),
        None => format!(
            "--lang `{tag}`: this pack has no `lang/{tag}/` language pack and its source language is `{source}`"
        ),
    };
    Err(Finding::new(
        "preview",
        Location::File,
        rules::CASE_REFERENCE,
        message,
    ))
}

/// The grammar's request plus `--state`'s file, read here because the parser
/// touches no filesystem (spec §1).
fn request(args: &PreviewArgs, language: Option<String>) -> Result<PreviewRequest, Finding> {
    let state = match &args.state {
        Some(path) => state_overrides(path)?,
        None => Vec::new(),
    };
    Ok(PreviewRequest {
        scene: args.scene.clone(),
        at: args.at.clone(),
        state,
        picks: args.picks.clone(),
        language,
    })
}

/// A `--state` file as the overrides the generated case carries: a RON map in
/// `state.ron`'s form, in key order so the generated case is stable.
fn state_overrides(path: &Path) -> Result<Vec<(String, StateValue)>, Finding> {
    let fail = |message: String| {
        Finding::new(
            "preview",
            Location::File,
            rules::CASE_REFERENCE,
            format!("--state {}: {message}", path.display()),
        )
    };
    let text =
        std::fs::read_to_string(path).map_err(|error| fail(format!("cannot read it: {error}")))?;
    let map = unmei_engine::pack_ron::decode_state(&text).map_err(fail)?;
    let mut state: Vec<(String, StateValue)> = map.into_iter().collect();
    state.sort_by(|left, right| left.0.cmp(&right.0));
    Ok(state)
}

/// Print findings in §8's shape and report the failure.
fn report_findings(mut findings: Vec<Finding>, format: Format) -> u8 {
    report::print(&mut findings, format, "preview");
    output::FAIL
}
