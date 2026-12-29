//! The pack-level loads and checked inventories a command performs, in one
//! place and counted, so a seam can prove a command prepares each input once.
//!
//! Every `lang::load`, `ui::load` and `CheckedPack::new` the library runs goes
//! through this module. A whole-pack load already reads `lang/` and `ui/` once,
//! so the counts tell a re-read apart from the one load a command needs.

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

#[cfg(test)]
mod counted {
    use std::cell::Cell;

    use super::Counts;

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

    pub(super) fn bump(record: impl FnOnce(&mut Counts)) {
        COUNTS.with(|counts| {
            let mut value = counts.get();
            record(&mut value);
            counts.set(value);
        });
    }

    pub(super) fn get() -> Counts {
        COUNTS.with(Cell::get)
    }

    pub(super) fn reset() {
        COUNTS.with(|counts| counts.set(Counts::default()));
    }
}

#[cfg(not(test))]
mod counted {
    use super::Counts;

    pub(super) fn bump(record: impl FnOnce(&mut Counts)) {
        let _ = record;
    }
}

/// Load the pack, counting it.
pub fn pack(root: &Path) -> Result<LoadedPack, Vec<Finding>> {
    counted::bump(|counts| counts.packs += 1);
    load_pack(root)
}

/// Load the `lang/` folders, counting it.
pub fn languages(root: &Path, pack: Option<&Pack>) -> LangOutcome {
    counted::bump(|counts| counts.languages += 1);
    lang::load(root, pack)
}

/// Load the `ui/` plugin, counting it.
pub fn plugin(root: &Path) -> PluginOutcome {
    counted::bump(|counts| counts.plugins += 1);
    ui::load(root)
}

/// Record one checked Pack-key inventory construction.
pub(crate) fn inventory() {
    counted::bump(|counts| counts.inventories += 1);
}

/// This thread's counts so far.
#[cfg(test)]
pub fn counts() -> Counts {
    counted::get()
}

/// Zero this thread's counts.
#[cfg(test)]
pub fn reset() {
    counted::reset();
}
