//! The family's speaker match (plugin family S8, U7), shared by every plugin
//! that names a speaker.
//!
//! A say-line's speaker resolves to the NPC whose `name` equals it, else to the
//! NPC whose id equals it, ignoring case. A key — a voice's, a lint rule's
//! `speakers` entry, a speaker style's — resolves the same way, and otherwise
//! stands for the raw speaker text. The match is its own piece, so stage focus
//! (S8), per-speaker style (U7) and the authoring profile's voices all read the
//! rule from here instead of restating it (authoring-profile spec §2).
//!
//! A pack's NPC table is folded once when the match is built, so a lookup is a
//! map read rather than a scan of every NPC, and a text that already reads in
//! lowercase — nearly every speaker key and id — is looked up where it stands.

use std::cell::RefCell;
use std::collections::HashMap;

use super::Npc;

/// A pack's NPCs, matched by the speaker text a line or a key names.
pub struct Speakers<'a> {
    by_name: HashMap<String, &'a Npc>,
    by_id: HashMap<String, &'a Npc>,
    scratch: RefCell<String>,
}

impl<'a> Speakers<'a> {
    pub fn new(npcs: &'a HashMap<String, Npc>) -> Self {
        let mut by_name = HashMap::with_capacity(npcs.len());
        let mut by_id = HashMap::with_capacity(npcs.len());
        for npc in npcs.values() {
            keep_earliest(&mut by_name, npc.name.to_lowercase(), npc);
            keep_earliest(&mut by_id, npc.id.to_lowercase(), npc);
        }
        Speakers {
            by_name,
            by_id,
            scratch: RefCell::new(String::new()),
        }
    }

    /// The NPC a say-line's speaker names: the one whose `name` equals it, else
    /// the one whose id equals it, ignoring case (S8). `None` is a speaker with
    /// no NPC, such as a one-off `Teacher`.
    pub fn npc(&self, speaker: &str) -> Option<&'a Npc> {
        let mut scratch = self.scratch.borrow_mut();
        let wanted = fold_into(speaker, &mut scratch);
        self.by_name
            .get(wanted)
            .or_else(|| self.by_id.get(wanted))
            .copied()
    }

    /// Whether `key` names the same speaker as a line spoken by `speaker`
    /// (authoring-profile spec §2): both name one NPC, or, with no NPC, the key
    /// is the raw speaker text.
    pub fn applies(&self, key: &str, speaker: &str) -> bool {
        match (self.npc(key), self.npc(speaker)) {
            (Some(key), Some(npc)) => key.id == npc.id,
            (None, None) => self.same(key, speaker),
            _ => false,
        }
    }

    /// Whether two speaker texts read as one, ignoring case.
    fn same(&self, left: &str, right: &str) -> bool {
        if !has_case(left) && !has_case(right) {
            return left == right;
        }
        let mut scratch = self.scratch.borrow_mut();
        let left = fold_into(left, &mut scratch);
        right.to_lowercase() == left
    }
}

/// For each key of `keys` in order, the earlier key that names the same speaker,
/// if one does: two keys that resolve to one speaker are one entry written
/// twice. Every format reports the collision in its own words at its own path.
pub(crate) fn collisions<'a>(keys: &[&'a String], cast: &Speakers<'_>) -> Vec<Option<&'a str>> {
    keys.iter()
        .enumerate()
        .map(|(index, key)| {
            keys[..index]
                .iter()
                .find(|earlier| cast.applies(key.as_str(), earlier.as_str()))
                .map(|earlier| earlier.as_str())
        })
        .collect()
}

/// Keep the lowest-id NPC under a folded key, so a name two NPCs share resolves
/// to one of them on every run, and the findings built from it never move.
fn keep_earliest<'a>(map: &mut HashMap<String, &'a Npc>, key: String, npc: &'a Npc) {
    match map.get_mut(&key) {
        Some(existing) if existing.id <= npc.id => {}
        Some(existing) => *existing = npc,
        None => {
            map.insert(key, npc);
        }
    }
}

/// Whether `text` holds a character its lowercase differs from.
fn has_case(text: &str) -> bool {
    text.chars()
        .any(|character| character.to_lowercase().ne(std::iter::once(character)))
}

/// `text` lowercased, in `scratch` when that changes it and as it stands
/// otherwise.
fn fold_into<'t>(text: &'t str, scratch: &'t mut String) -> &'t str {
    if has_case(text) {
        scratch.clear();
        scratch.push_str(&text.to_lowercase());
        scratch.as_str()
    } else {
        text
    }
}
