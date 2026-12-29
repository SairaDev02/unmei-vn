//! Pack load and the boot park: the one place `Runtime` is created.

use std::path::Path;

use bevy::prelude::*;
use unmei_engine::runner::RunnerError;
use unmei_engine::save::StagingState;
use unmei_engine::stage::{Stage, StageOutcome};
use unmei_engine::ScriptRunner;

use crate::failure::{Failure, FailureRow, Failures, StartupFailure};
use crate::menu::MenuState;
use crate::Runtime;
use crate::RuntimeConfig;

/// The pack's `ui/` plugin outcome, as the one boot load found it (spec §8).
///
/// [`unmei_engine::load_pack`] already reads the folder, so nothing loads it a
/// second time: the renderer picks the look in force from here, and the pack
/// keeps playing whatever the outcome was.
#[derive(Resource, Clone, Debug)]
pub(crate) struct PackPlugin(pub unmei_engine::ui::PluginOutcome);

/// The stage description the play surface draws every background and sprite
/// from (stage plugin spec §1, §2): the pack's stage plugin when it loaded, and
/// the reference stage for a pack without `stage/` or one whose plugin failed
/// (plugin family F3).
#[derive(Resource, Clone, Debug, PartialEq)]
pub(crate) struct StageLook(pub(crate) Stage);

impl StageLook {
    /// The stage a boot draws with. A failed plugin drops the whole plugin for
    /// the reference stage; what it reported is logged at the load site.
    pub(crate) fn choose(outcome: &StageOutcome) -> StageLook {
        match outcome {
            StageOutcome::Loaded(stage) => StageLook(stage.clone()),
            StageOutcome::Absent | StageOutcome::Failed(_) => StageLook(Stage::reference()),
        }
    }
}

/// The pack load result a launch already produced, handed to `setup_pack` so
/// boot reads the pack from disk once instead of loading it a second time.
#[derive(Resource)]
pub struct StartupPack(pub Option<Result<unmei_engine::LoadedPack, Vec<unmei_engine::Finding>>>);

/// The folded speaker lookup of the loaded pack's NPCs, built once per pack load.
#[derive(Resource)]
pub(crate) struct CastIndex(pub(crate) unmei_engine::SpeakerIndex);

/// A speaker match over `runtime`'s pack, borrowing the cached [`CastIndex`] when
/// the app loaded one and folding the table only in hermetic tests that insert a
/// `Runtime` without `setup_pack`.
pub(crate) fn speakers<'a>(
    cache: Option<&'a CastIndex>,
    runtime: &'a Runtime,
) -> unmei_engine::Speakers<'a> {
    let npcs = &runtime.runner.pack().npcs;
    match cache {
        Some(cache) => unmei_engine::Speakers::from_index(&cache.0, npcs),
        None => unmei_engine::Speakers::new(npcs),
    }
}

#[cfg(test)]
thread_local! {
    static PACK_LOADS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn take_pack_loads() -> usize {
    PACK_LOADS.with(|count| count.replace(0))
}

pub(crate) fn load_pack(
    pack_root: &Path,
) -> Result<unmei_engine::LoadedPack, Vec<unmei_engine::Finding>> {
    #[cfg(test)]
    PACK_LOADS.with(|count| count.set(count.get() + 1));
    unmei_engine::load_pack(pack_root)
}

/// Load the pack and start the runner. A bad pack no longer exits: record the
/// canonicalised path, the whole error list and how the path was chosen for the
/// startup error screen, report it once (row 1), and leave `Runtime` absent so
/// the play path stays shut.
pub(crate) fn setup_pack(
    mut commands: Commands,
    config: Res<RuntimeConfig>,
    startup: Option<ResMut<crate::layout::StartupPack>>,
    mut failures: Failures,
    mut menu: ResMut<MenuState>,
    mut read_log: ResMut<crate::read_log::ReadLogState>,
    session_log: Option<Res<crate::failure::SessionLog>>,
) {
    let loaded = match startup {
        Some(mut startup) => match startup.0.take() {
            Some(result) => result,
            None => load_pack(&config.pack_root),
        },
        None => load_pack(&config.pack_root),
    };
    let loaded = match loaded {
        Ok(loaded) => loaded,
        Err(errors) => {
            let pack_root = config
                .pack_root
                .canonicalize()
                .unwrap_or_else(|_| config.pack_root.clone());
            let detail = errors
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n");
            failures.report(Failure::new(
                FailureRow::PackLoad,
                format!("pack `{}`:\n{detail}", pack_root.display()),
            ));
            commands.insert_resource(StartupFailure::Pack {
                pack_root,
                errors,
                defaulted: config.pack_origin == crate::launch::PackOrigin::Defaulted,
                log_opened: session_log.is_some(),
            });
            return;
        }
    };
    for warning in &loaded.warnings {
        // Row 2: a real but non-fatal pack warning — logged, never shown.
        failures.report(Failure::new(FailureRow::PackWarning, warning.to_string()));
    }

    let plugin_copy = loaded
        .plugin
        .plugin()
        .map(|plugin| plugin.manifest.copy.clone())
        .unwrap_or_default();
    let languages = loaded.lang.languages().cloned().unwrap_or_default();
    menu.language_available = !languages.is_empty();
    commands.insert_resource(crate::language::PackLanguages::new(
        loaded.pack.manifest.language.clone(),
        languages,
        plugin_copy,
    ));
    commands.insert_resource(PackPlugin(loaded.plugin));
    if let StageOutcome::Failed(findings) = &loaded.stage {
        for finding in findings {
            warn!(
                "the stage plugin is not used; the reference stage draws: {}",
                finding.text_line()
            );
        }
    }
    let stage = StageLook::choose(&loaded.stage);
    let pack_root = loaded.pack.root.clone();
    let asset_root = config.asset_root.clone();
    let cast = unmei_engine::SpeakerIndex::new(&loaded.pack.npcs);
    let mut runtime = Runtime {
        runner: ScriptRunner::new(loaded.pack),
        staging: StagingState::default(),
        pack_root,
        asset_root,
    };

    // The boot run: carry the entry scene to its first wait and apply its
    // leading commands, so the staging behind the title is the opening frame.
    // It deliberately does **not** arm an autosave or dispatch a Decision —
    // those are `drive_script`'s jobs and stay gated behind the title.
    if let Err(error) = park_at_entry(&mut runtime, &stage.0) {
        // Row 13 — defensive: the entry scene's first run never parks. The
        // title still shows; the hold keeps play from stepping the runner.
        failures.report_runner_call(error);
    }
    commands.insert_resource(stage);

    // Read the log exactly once, after the pack is known good. A rejected pack
    // returned above and never reads or writes the file.
    crate::read_log::load_once(
        runtime.runner.pack(),
        &mut read_log,
        &mut failures.outlets(),
    );

    // The first frame after a successful load is the title; it reads the slots
    // once for Continue's line and enablement. Only this boot entry announces
    // the title: a later `Exit to title` returns to a screen already shown.
    menu.enter_title(runtime.runner.pack(), runtime.runner.scene_id());
    crate::session_lines::title_ready();

    commands.insert_resource(runtime);
    commands.insert_resource(CastIndex(cast));
    commands.insert_resource(super::DecisionChannel {
        resolver: config.decisions.clone(),
    });
}

/// Rebuild the runner at the pack's entry scene with its declared initial
/// state, run it once to its first wait, and apply the leading staging. Shared
/// by the boot load and New Game's reset, so the two cannot drift; it arms no
/// autosave and dispatches no Decision. A run that never parks
/// ([`RunnerError::WaitFreeCycle`]) applies no staging and is returned for the
/// caller to report as row 13.
pub(crate) fn park_at_entry(runtime: &mut Runtime, stage: &Stage) -> Result<(), RunnerError> {
    let pack = runtime.runner.pack().clone();
    runtime.runner = ScriptRunner::new(pack);
    runtime.staging = StagingState::default();
    let outcome = runtime.runner.run()?;
    runtime.staging.apply_with(stage, &outcome.staged);
    Ok(())
}
