//! The layout rules (ui-plugin spec §9, R22): the player lays every surface out
//! at 1280×720 in every fixture state of §12 and judges what the layout gives,
//! so a plugin whose control sits off the frame, at no size, behind an opaque
//! box or too dim to read is caught before a player meets it.
//!
//! [`snapshot`] reads one settled app into plain data — rects, draw order, the
//! effective opacity, the fills behind each text — and [`rules`] judges that
//! data with no Bevy in reach. The split keeps the arithmetic testable and lets
//! the check, the preview and the boot judge with one function.
//!
//! [`plugin_findings`] is that function: §8's static findings and §9's layout
//! findings over the states the caller reaches, which is why the check's report
//! and a launch cannot disagree about what a pack's look is worth (spec §10,
//! rule 25).

pub(crate) mod rules;
pub(crate) mod snapshot;
pub(crate) mod states;
#[cfg(test)]
mod tests;

use std::path::Path;

use unmei_engine::ui::PluginOutcome;
use unmei_engine::{Finding, Pack};

pub(crate) use rules::findings;

use crate::states::Fixture;

/// The pack's plugin as the check, the preview and the boot all read it: the
/// static rules' findings plus the layout rules' findings over `fixtures`.
///
/// A plugin that failed a static rule has no tree to lay out, so its findings
/// are the whole answer. A pack that brings no `ui/` of its own is not laid out:
/// the reference look's own pass is proven once, by its test, rather than on
/// every pack that borrows it.
pub fn plugin_findings(
    pack_root: &Path,
    pack: &Pack,
    plugin: &PluginOutcome,
    fixtures: Vec<Fixture>,
) -> Vec<Finding> {
    plugin_language_findings(pack_root, pack, plugin, vec![fixtures])
}

/// The pack's plugin judged over one slate per language: the static findings
/// once, and the layout findings of every valid language the pack offers,
/// deduplicated across languages.
pub fn plugin_language_findings(
    pack_root: &Path,
    pack: &Pack,
    plugin: &PluginOutcome,
    slates: Vec<Vec<Fixture>>,
) -> Vec<Finding> {
    let mut out = plugin.findings().to_vec();
    if matches!(plugin, PluginOutcome::Loaded(_)) && pack_root.join("ui").is_dir() {
        let mut laid = Vec::new();
        for fixtures in slates {
            laid.extend(states::judge_states(pack_root, pack, fixtures).0);
        }
        out.extend(states::dedupe(laid));
    }
    out
}

/// The plugin as a launch reads it: the static rules plus the layout rules over
/// the title states the player meets before touching anything (spec §10).
///
/// The check judges every state of §12, so its findings are a superset of these
/// and a pack that passes the check never shows the Notice (rule 25). A pack
/// that does not load draws no surface at all: the error screen owns it.
pub fn boot_findings(pack_root: &Path) -> Vec<Finding> {
    let Ok(loaded) = unmei_engine::load_pack(pack_root) else {
        return Vec::new();
    };
    let stage_backgrounds: Vec<String> = loaded
        .stage
        .stage()
        .map(|stage| stage.backgrounds.ids().cloned().collect())
        .unwrap_or_default();
    let fixtures = crate::states::slate(
        &loaded.pack,
        &crate::states::Plan {
            stage_backgrounds,
            stage_positions: loaded.stage.stage().is_some(),
            ..Default::default()
        },
    )
    .into_iter()
    .filter(|fixture| fixture.name.starts_with("title-"))
    .collect();
    plugin_findings(pack_root, &loaded.pack, &loaded.plugin, fixtures)
}

/// Load the pack and judge its plugin the way a launch does: what `main` hands
/// to [`PluginFailure`](crate::failure::PluginFailure) before the app exists.
pub fn judge_pack(pack_root: &Path) -> Option<crate::failure::PluginFailure> {
    crate::failure::PluginFailure::of(boot_findings(pack_root))
}
