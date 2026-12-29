//! The pack-level loads and checked inventories a command performs, in one
//! place and counted, so a seam can prove a command prepares each input once.
//!
//! A whole-pack load already reads `lang/` and `ui/` once, so the counts tell a
//! second read of either apart from the one load a command needs.

use std::cell::Cell;
use std::path::Path;

use unmei_engine::lang::{self, LangOutcome};
use unmei_engine::ui::{self, PluginOutcome};
use unmei_engine::{load_pack, Finding, LoadedPack, Pack};

/// How many times this thread has run each expensive boundary.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    /// Whole-pack loads ([`unmei_engine::load_pack`]), each reading `lang/` and `ui/` once.
    pub packs: usize,
    /// Standalone `lang::load` calls, beyond the pack load.
    pub languages: usize,
    /// Standalone `ui::load` calls, beyond the pack load.
    pub plugins: usize,
    /// `CheckedPack::new` calls.
    pub inventories: usize,
}

thread_local! {
    static COUNTS: Cell<Counts> = const {
        Cell::new(Counts {
            packs: 0,
            languages: 0,
            plugins: 0,
            inventories: 0,
        })
    };
}

fn bump(record: impl FnOnce(&mut Counts)) {
    COUNTS.with(|counts| {
        let mut value = counts.get();
        record(&mut value);
        counts.set(value);
    });
}

/// This thread's counts so far.
pub fn counts() -> Counts {
    COUNTS.with(Cell::get)
}

/// Zero this thread's counts.
pub fn reset() {
    COUNTS.with(|counts| counts.set(Counts::default()));
}

/// Load the pack, counting it.
pub fn pack(root: &Path) -> Result<LoadedPack, Vec<Finding>> {
    bump(|counts| counts.packs += 1);
    load_pack(root)
}

/// Load the `lang/` folders on their own, counting it.
pub fn languages(root: &Path, pack: Option<&Pack>) -> LangOutcome {
    bump(|counts| counts.languages += 1);
    lang::load(root, pack)
}

/// Load the `ui/` plugin on its own, counting it.
pub fn plugin(root: &Path) -> PluginOutcome {
    bump(|counts| counts.plugins += 1);
    ui::load(root)
}

/// Record one checked Pack-key inventory construction.
pub(crate) fn inventory() {
    bump(|counts| counts.inventories += 1);
}
