//! The layout rules (ui-plugin spec §9, R22): the player lays every surface out
//! at 1280×720 in every fixture state of §12 and judges what the layout gives,
//! so a plugin whose control sits off the frame, at no size, behind an opaque
//! box or too dim to read is caught before a player meets it.
//!
//! [`snapshot`] reads one settled app into plain data — rects, draw order, the
//! effective opacity, the fills behind each text — and [`rules`] judges that
//! data with no Bevy in reach. The split keeps the arithmetic testable and lets
//! the check and the boot judge with one function.

pub(crate) mod rules;
pub(crate) mod snapshot;
pub(crate) mod states;
#[cfg(test)]
mod tests;

use unmei_engine::Finding;

pub(crate) use rules::findings;

/// The states a launch reaches before the player touches anything: the title as
/// it first draws, and with a save beside the pack, its Continue face. §10 has
/// the boot judge the surfaces it builds through the same code as the check.
pub fn boot_findings(pack_root: &std::path::Path) -> Vec<Finding> {
    if !pack_root.join("ui").is_dir() {
        return Vec::new();
    }
    let Ok(loaded) = unmei_engine::load_pack(pack_root) else {
        return Vec::new();
    };
    let slate = crate::states::slate(&loaded.pack, &crate::states::Plan::default())
        .into_iter()
        .filter(|fixture| fixture.name.starts_with("title-"));
    states::findings(pack_root, &loaded.pack, slate.collect())
}
