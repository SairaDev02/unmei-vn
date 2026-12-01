//! §9's layout rules inside `--check` (ui-plugin spec §9, §10, R22, R24).
//!
//! The check reaches every fixture state of §12 through the same state planner
//! and the same take runner the preview uses, but with the renderer-free layout
//! app: no window, no GPU, no frame written. Each state's app is laid out at
//! 1280×720, the surfaces the pack's own plugin draws are read into plain data,
//! and rules 14, 15 and 16 judge them.
//!
//! Only a pack that brings a look of its own is judged: the reference look's own
//! pass is proven by its test, once, rather than on every pack that borrows it.
//! A pack whose plugin failed is reported by the static rules and not laid out.
//! The states a pack cannot reach are the preview's report (§12), so the check
//! stays about what the pack does have.

use std::path::Path;

use unmei_engine::ui::PluginOutcome;
use unmei_engine::{Finding, Pack};

/// Every layout finding this pack's §12 states give.
pub(crate) fn findings(
    pack_root: &Path,
    pack: &Pack,
    plugin: Option<&PluginOutcome>,
) -> Vec<Finding> {
    let brings_look =
        matches!(plugin, Some(PluginOutcome::Loaded(_)) if pack_root.join("ui").is_dir());
    if !brings_look {
        return Vec::new();
    }
    crate::layout::states::findings(
        pack_root,
        pack,
        crate::states::slate(pack, &crate::states::Plan::default()),
    )
}
