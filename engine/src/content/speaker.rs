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
//! A pack's NPC table is folded once into a [`SpeakerIndex`], so a lookup is a
//! map read rather than a scan of every NPC, and a text that already reads in
//! lowercase — nearly every speaker key and id — is looked up where it stands.

use std::cell::RefCell;
use std::collections::HashMap;

use super::Npc;

/// One folded lookup hit: the NPC map key and the NPC's own id for tie-breaks.
#[derive(Clone, Debug)]
struct CastEntry {
    key: String,
    id: String,
}

/// The folded speaker lookup of one NPC table, built once and reusable across
/// every [`Speakers`] handle that borrows it instead of folding the table again.
#[derive(Clone, Debug, Default)]
pub struct SpeakerIndex {
    by_name: HashMap<String, CastEntry>,
    by_id: HashMap<String, CastEntry>,
}

impl SpeakerIndex {
    pub fn new(npcs: &HashMap<String, Npc>) -> Self {
        let mut by_name = HashMap::with_capacity(npcs.len());
        let mut by_id = HashMap::with_capacity(npcs.len());
        for (key, npc) in npcs {
            let entry = CastEntry {
                key: key.clone(),
                id: npc.id.clone(),
            };
            keep_earliest(&mut by_name, npc.name.to_lowercase(), entry.clone());
            keep_earliest(&mut by_id, npc.id.to_lowercase(), entry);
        }
        SpeakerIndex { by_name, by_id }
    }
}

/// A pack's NPCs, matched by the speaker text a line or a key names.
pub struct Speakers<'a> {
    index: Index<'a>,
    npcs: &'a HashMap<String, Npc>,
}

enum Index<'a> {
    Borrowed(&'a SpeakerIndex),
    Owned(SpeakerIndex),
}

impl<'a> Speakers<'a> {
    pub fn new(npcs: &'a HashMap<String, Npc>) -> Self {
        Self {
            index: Index::Owned(SpeakerIndex::new(npcs)),
            npcs,
        }
    }

    /// A match over a [`SpeakerIndex`] already folded for `npcs`.
    pub fn from_index(index: &'a SpeakerIndex, npcs: &'a HashMap<String, Npc>) -> Self {
        Self {
            index: Index::Borrowed(index),
            npcs,
        }
    }

    fn index(&self) -> &SpeakerIndex {
        match &self.index {
            Index::Borrowed(index) => index,
            Index::Owned(index) => index,
        }
    }

    /// The NPC a say-line's speaker names: the one whose `name` equals it, else
    /// the one whose id equals it, ignoring case (S8). `None` is a speaker with
    /// no NPC, such as a one-off `Teacher`.
    pub fn npc(&self, speaker: &str) -> Option<&'a Npc> {
        let index = self.index();
        let entry = with_folded(speaker, |wanted| {
            index
                .by_name
                .get(wanted)
                .or_else(|| index.by_id.get(wanted))
        })?;
        self.npcs.get(&entry.key)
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
        with_folded(left, |left| right.to_lowercase() == left)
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
fn keep_earliest(map: &mut HashMap<String, CastEntry>, key: String, entry: CastEntry) {
    match map.get_mut(&key) {
        Some(existing) if existing.id <= entry.id => {}
        Some(existing) => *existing = entry,
        None => {
            map.insert(key, entry);
        }
    }
}

thread_local! {
    static FOLDED: RefCell<String> = const { RefCell::new(String::new()) };
}

fn with_folded<R>(text: &str, f: impl FnOnce(&str) -> R) -> R {
    if !has_case(text) {
        return f(text);
    }
    FOLDED.with(|cell| {
        let mut buffer = cell.borrow_mut();
        buffer.clear();
        buffer.push_str(&text.to_lowercase());
        f(buffer.as_str())
    })
}

/// Whether `text` holds a character its lowercase differs from.
fn has_case(text: &str) -> bool {
    text.chars()
        .any(|character| character.to_lowercase().ne(std::iter::once(character)))
}
