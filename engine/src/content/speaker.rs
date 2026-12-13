//! The family's speaker match (plugin family S8, U7), shared by every plugin
//! that names a speaker.
//!
//! A say-line's speaker resolves to the NPC whose `name` equals it, else to the
//! NPC whose id equals it, ignoring case. A key — a voice's, a lint rule's
//! `speakers` entry, a speaker style's — resolves the same way, and otherwise
//! stands for the raw speaker text. The match is its own piece, so stage focus
//! (S8), per-speaker style (U7) and the authoring profile's voices all read the
//! rule from here instead of restating it (authoring-profile spec §2).

use std::collections::HashMap;

use super::Npc;

/// A pack's NPCs, matched by the speaker text a line or a key names.
pub struct Speakers<'a> {
    npcs: &'a HashMap<String, Npc>,
}

impl<'a> Speakers<'a> {
    pub fn new(npcs: &'a HashMap<String, Npc>) -> Self {
        Speakers { npcs }
    }

    /// The NPC a say-line's speaker names: the one whose `name` equals it, else
    /// the one whose id equals it, ignoring case (S8). `None` is a speaker with
    /// no NPC, such as a one-off `Teacher`.
    pub fn npc(&self, speaker: &str) -> Option<&'a Npc> {
        self.named_by(|npc| same(&npc.name, speaker))
            .or_else(|| self.named_by(|npc| same(&npc.id, speaker)))
    }

    /// Whether `key` names the same speaker as a line spoken by `speaker`
    /// (authoring-profile spec §2): both name one NPC, or, with no NPC, the key
    /// is the raw speaker text.
    pub fn applies(&self, key: &str, speaker: &str) -> bool {
        match (self.npc(key), self.npc(speaker)) {
            (Some(key), Some(npc)) => key.id == npc.id,
            (None, None) => same(key, speaker),
            _ => false,
        }
    }

    /// The lowest-id NPC the predicate accepts, so a name two NPCs share
    /// resolves to one of them on every run, and the findings built from it
    /// never move.
    fn named_by(&self, accept: impl Fn(&Npc) -> bool) -> Option<&'a Npc> {
        self.npcs
            .values()
            .filter(|npc| accept(npc))
            .min_by_key(|npc| npc.id.as_str())
    }
}

/// Whether two speaker texts name the same speaker, ignoring case.
fn same(left: &str, right: &str) -> bool {
    left.to_lowercase() == right.to_lowercase()
}
