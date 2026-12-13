//! The family's speaker match (plugin family S8, U7), tested apart from every
//! plugin that uses it: the NPC a say-line's speaker names, and whether a key
//! names the same speaker as a line.

use std::collections::HashMap;

use unmei_engine::{Npc, Speakers};

fn npc(id: &str, name: &str) -> Npc {
    Npc {
        id: id.to_string(),
        name: name.to_string(),
        model: None,
        decisions: HashMap::new(),
    }
}

fn pack(npcs: &[(&str, &str)]) -> HashMap<String, Npc> {
    npcs.iter()
        .map(|(id, name)| ((*id).to_string(), npc(id, name)))
        .collect()
}

/// S8: the NPC whose `name` equals the speaker, else the NPC whose id equals
/// it, ignoring case.
#[test]
fn a_speaker_resolves_by_name_then_by_id_ignoring_case() {
    let npcs = pack(&[("ace", "Ace Tanaka")]);
    let speakers = Speakers::new(&npcs);

    for speaker in ["Ace Tanaka", "ace tanaka", "ACE TANAKA", "ace", "ACE"] {
        assert_eq!(
            speakers.npc(speaker).map(|npc| npc.id.as_str()),
            Some("ace"),
            "`{speaker}` names Ace Tanaka"
        );
    }
    assert!(
        speakers.npc("Teacher").is_none(),
        "a one-off speaker names no NPC"
    );
}

/// The name is asked first: an NPC's id that another NPC carries as its name
/// resolves to the named one.
#[test]
fn a_name_wins_over_an_id() {
    let npcs = pack(&[("ace", "Mira"), ("mira", "Somebody Else")]);
    let speakers = Speakers::new(&npcs);

    assert_eq!(
        speakers.npc("Mira").map(|npc| npc.id.as_str()),
        Some("ace"),
        "the name is the match that wins"
    );
}

/// A name two NPCs share resolves to the same one on every run, so the findings
/// built from it never move.
#[test]
fn a_name_two_npcs_share_resolves_to_the_lower_id() {
    let npcs = pack(&[("bob", "Twin"), ("ace", "Twin")]);
    let speakers = Speakers::new(&npcs);

    assert_eq!(speakers.npc("Twin").map(|npc| npc.id.as_str()), Some("ace"));
}

/// U7 and spec §2: a key names an NPC, or else stands for the raw speaker text,
/// and it applies to a line when both name the same speaker.
#[test]
fn a_key_applies_by_npc_and_by_raw_speaker_text() {
    let npcs = pack(&[("ace", "Ace Tanaka")]);
    let speakers = Speakers::new(&npcs);

    for key in ["ace", "ACE", "Ace Tanaka", "ace tanaka"] {
        assert!(
            speakers.applies(key, "Ace Tanaka"),
            "`{key}` keys the NPC by its id or its name"
        );
        assert!(
            speakers.applies("ACE TANAKA", key),
            "`{key}` is a speaker too"
        );
    }

    assert!(
        speakers.applies("Narrator", "narrator"),
        "a speaker with no NPC is keyed by its text, ignoring case"
    );
    assert!(speakers.applies("Teacher", "TEACHER"));

    assert!(
        !speakers.applies("Teacher", "Narrator"),
        "two raw speakers are two speakers"
    );
    assert!(
        !speakers.applies("ace", "Narrator"),
        "an NPC's key does not key a speaker with no NPC"
    );
    assert!(
        !speakers.applies("Teacher", "Ace Tanaka"),
        "a raw key does not key an NPC"
    );
}
