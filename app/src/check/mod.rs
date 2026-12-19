//! `unmei-play --check`: one pack-wide report without a play session (spec
//! §1, §6–§8).
//!
//! The check loads the pack exactly as the boot does, adds the pack's flow lint,
//! the referenced asset files it does not have or cannot decode, and every
//! finding from its Keiko cases, then reports them in §3's order. It opens no
//! window and reads no sidecar or credential file. When the pack fails to load,
//! its findings, its plugin's and the case parser's are all that can be
//! reported: the flow lint, the asset rules and the reference checks all need
//! the loaded pack, which a failed load does not return. The plugin belongs to
//! the pack's folder rather than to the pack's content, so its rules run either
//! way (ui-plugin spec §8).
//!
//! The findings list is built here, once, so a rule family added later pushes
//! its findings into the same list and inherits the one sort and one output. A
//! pack's UI plugin is such a family: its outcome arrives with the loaded pack
//! and never depends on whether the rest of the pack loaded (ui-plugin spec §8).
//! The pack's authoring profile is another: §6 reads it with the engine module
//! after `load_pack`, so its rules are judged against the pack's own scenes and
//! speakers, and its voices meet the pack's say-lines. A pack that fails to load
//! still reports the profile's own file findings, because those need nothing from
//! the pack. The plugin's speaker styles are a third: which speaker a key names,
//! and whether any say-line is spoken by it, are the pack's facts, so they are
//! judged here too, beside the profile's voices (sounds and speaker style spec
//! §4, §10).

mod cases;
mod decode;
pub(crate) mod report;

use std::path::Path;

use crate::launch::Format;

/// Run the check. Returns the process exit code: 0 with no error finding, 1
/// with at least one. A usage error returns 2 before this function runs.
pub fn run(pack_root: &Path, format: Format) -> u8 {
    let mut findings = Vec::new();
    let mut plugin: Option<unmei_engine::ui::PluginOutcome> = None;
    let mut stage_plugin: Option<unmei_engine::stage::Stage> = None;
    let mut languages: Option<unmei_engine::lang::LangOutcome> = None;
    let mut catalog: Option<std::sync::Arc<crate::language::LanguageCatalog>> = None;
    let pack = match unmei_engine::load_pack(pack_root) {
        Ok(loaded) => {
            findings.extend(loaded.warnings);
            findings.extend_from_slice(loaded.stage.findings());
            findings.extend_from_slice(loaded.lang.findings());
            catalog = Some(std::sync::Arc::new(crate::language::LanguageCatalog {
                source: loaded.pack.manifest.language.clone(),
                languages: loaded.lang.languages().cloned().unwrap_or_default(),
                plugin_copy: loaded
                    .plugin
                    .plugin()
                    .map(|plugin| plugin.manifest.copy.clone())
                    .unwrap_or_default(),
            }));
            stage_plugin = loaded.stage.stage().cloned();
            plugin = Some(loaded.plugin);
            languages = Some(loaded.lang);
            Some(loaded.pack)
        }
        Err(errors) => {
            findings.extend(errors);
            findings.extend_from_slice(unmei_engine::ui::load(pack_root).findings());
            findings.extend_from_slice(unmei_engine::stage::load(pack_root).findings());
            findings.extend_from_slice(unmei_engine::lang::load(pack_root, None).findings());
            None
        }
    };
    let profile = unmei_engine::author::load(pack_root, pack.as_ref());
    findings.extend_from_slice(profile.findings());
    if let (Some(profile), Some(pack)) = (profile.profile(), pack.as_ref()) {
        findings.extend(unmei_engine::author::findings(profile, pack));
    }
    if let (Some(profile), Some(pack), Some(languages)) =
        (profile.profile(), pack.as_ref(), languages.as_ref())
    {
        findings.extend(unmei_engine::author::translation_findings(
            profile, pack, languages,
        ));
    }
    if let (Some(plugin), Some(pack)) = (
        plugin.as_ref().and_then(|outcome| outcome.plugin()),
        pack.as_ref(),
    ) {
        findings.extend(unmei_engine::ui::speaker_findings(plugin, pack));
    }
    if let (Some(stage), Some(pack)) = (stage_plugin.as_ref(), pack.as_ref()) {
        findings.extend(unmei_engine::stage::background_findings(stage, pack));
        findings.extend(unmei_engine::stage::npc_findings(stage, pack));
    }
    if let Some(pack) = pack.as_ref() {
        findings.extend(unmei_engine::flow::findings(pack));
        findings.extend(unmei_engine::stage::position_findings(pack));
        findings.extend(unmei_engine::stage::transition_findings(
            pack,
            stage_plugin.as_ref(),
        ));
        findings.extend(unmei_engine::stage::fx_findings(
            pack,
            stage_plugin.as_ref(),
        ));
        // §5: the engine lists every asset the pack's files reference and
        // reports the ones that are not there; the player decodes the rest.
        findings.extend(pack.missing_asset_findings());
        findings.extend(decode::findings(pack));
        if let Some(plugin) = plugin.as_ref() {
            let speakers: Vec<String> = plugin
                .plugin()
                .map(|loaded| loaded.tokens.speakers.keys().cloned().collect())
                .unwrap_or_default();
            let stage_backgrounds: Vec<String> = stage_plugin
                .as_ref()
                .map(|stage| stage.backgrounds.ids().cloned().collect())
                .unwrap_or_default();
            let stage_positions = stage_plugin.is_some();
            let mut tags = vec![None];
            if let Some(present) = languages.as_ref().and_then(|outcome| outcome.present()) {
                tags.extend(present.languages.keys().map(|tag| Some(tag.to_string())));
            }
            let slates = tags
                .into_iter()
                .map(|language| {
                    crate::states::slate(
                        pack,
                        &crate::states::Plan {
                            speakers: speakers.clone(),
                            stage_backgrounds: stage_backgrounds.clone(),
                            stage_positions,
                            language,
                            catalog: catalog.clone(),
                            ..Default::default()
                        },
                    )
                })
                .collect();
            findings.extend(crate::layout::plugin_language_findings(
                pack_root, pack, plugin, slates,
            ));
        }
    }
    findings.extend(cases::findings(pack_root, pack.as_ref()));

    let (errors, _) = report::print(&mut findings, format, "check");
    if errors == 0 {
        crate::keiko::output::PASS
    } else {
        crate::keiko::output::FAIL
    }
}
