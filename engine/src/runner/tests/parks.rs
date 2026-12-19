//! Say, choice and decision parks: staging effects, branch targets, and the
//! errors a mis-indexed choice or an unknown action lands on.

use super::*;

#[test]
fn parks_on_say_then_choice_with_staging() {
    let mut runner = ScriptRunner::new(demo_pack());

    let first = runner.run().unwrap();
    let (speaker, text) = say_text(first.wait.as_ref().unwrap());
    assert_eq!(speaker, "Narrator");
    assert!(text.starts_with("Morning light."));
    assert_eq!(
        first.staged,
        vec![
            bg("school_gate"),
            StageCommand::Play("music_morning".to_string()),
        ]
    );

    runner.advance_say().unwrap();
    let second = runner.run().unwrap();
    let (speaker, _) = say_text(second.wait.as_ref().unwrap());
    assert_eq!(speaker, "Ace");
    assert_eq!(
        second.staged,
        vec![StageCommand::Sprite {
            npc_id: "ace".to_string(),
            pose: "neutral".to_string(),
            position: None,
        }]
    );

    runner.advance_say().unwrap();
    let third = runner.run().unwrap();
    match third.wait.unwrap() {
        Wait::Choice { options } => {
            assert_eq!(options.len(), 2);
            assert_eq!(options[0].1, "ask_letter");
        }
        other => panic!("expected a choice, got {other:?}"),
    }
}

#[test]
fn a_sprite_at_position_stages_its_named_position() {
    let pack = test_pack(
        &[(
            "scene",
            "sprite ace neutral at far_right\nNarrator: Done.\n",
        )],
        HashMap::new(),
    );
    let mut runner = ScriptRunner::new(pack);
    let outcome = runner.run().unwrap();
    assert_eq!(
        outcome.staged,
        vec![StageCommand::Sprite {
            npc_id: "ace".to_string(),
            pose: "neutral".to_string(),
            position: Some(crate::stage::Position::FarRight),
        }]
    );
}

#[test]
fn hide_all_stages_hiding_every_sprite_and_keeps_the_background() {
    let pack = test_pack(
        &[(
            "scene",
            "bg school_gate\nsprite ace neutral\nsprite mira happy\nplay music_morning\nhide all\nNarrator: Done.\n",
        )],
        HashMap::new(),
    );
    let mut runner = ScriptRunner::new(pack);
    let outcome = runner.run().unwrap();
    let mut staging = crate::save::StagingState::default();
    staging.apply_all(&outcome.staged);

    assert!(staging.sprites.is_empty(), "every sprite is hidden");
    assert_eq!(staging.background.as_deref(), Some("school_gate"));
    assert_eq!(staging.bgm.as_deref(), Some("music_morning"));
    assert_eq!(say_text(outcome.wait.as_ref().unwrap()).1, "Done.");
}

#[test]
fn source_lookup_returns_uninterpolated_park_keys() {
    let pack = test_pack(
        &[(
            "scene",
            "Narrator: You have {letters_found} letters.\nchoice\n  \"Ask\" -> end\n  \"Leave\" -> end\nend\nlabel end\nNarrator: Done.\n",
        )],
        HashMap::from([("letters_found".to_string(), StateValue::Num(2.0))]),
    );
    let mut runner = ScriptRunner::new(pack);
    let say = runner.run().unwrap();
    assert_eq!(
        say_text(say.wait.as_ref().unwrap()).1,
        "You have 2 letters."
    );
    assert_eq!(
        runner.source_say_line(),
        Some(("scene", "Narrator", "You have {letters_found} letters."))
    );
    assert_eq!(runner.source_say(), runner.source_say_line());
    assert_eq!(runner.source_choices(), None);
    assert_eq!(runner.source_choice_texts(), None);

    runner.advance_say().unwrap();
    assert!(matches!(
        runner.run().unwrap().wait,
        Some(Wait::Choice { .. })
    ));
    assert_eq!(runner.source_say_line(), None);
    assert_eq!(
        runner.source_choice_texts(),
        Some(vec!["Ask".to_string(), "Leave".to_string()])
    );
    assert_eq!(
        runner.source_choices().map(|options| options
            .iter()
            .map(|(text, _)| text.as_str())
            .collect::<Vec<_>>()),
        Some(vec!["Ask", "Leave"])
    );
    runner.choose(0).unwrap();
    assert_eq!(runner.source_choices(), None);
    assert_eq!(runner.source_say_line(), None);
    let end = runner.run().unwrap();
    assert_eq!(say_text(end.wait.as_ref().unwrap()).1, "Done.");
    assert_eq!(
        runner.source_say_line(),
        Some(("scene", "Narrator", "Done."))
    );
}

#[test]
fn choose_branches_and_crosses_into_a_scene_file() {
    let mut runner = ScriptRunner::new(demo_pack());
    // Narrator -> Ace -> choice
    runner.run().unwrap();
    runner.advance_say().unwrap();
    runner.run().unwrap();
    runner.advance_say().unwrap();
    let choice = runner.run().unwrap();
    assert!(matches!(choice.wait, Some(Wait::Choice { .. })));

    // Option 1 = "Stay silent" -> label silence.
    runner.choose(1).unwrap();
    let after = runner.run().unwrap();
    let (speaker, text) = say_text(after.wait.as_ref().unwrap());
    assert_eq!(speaker, "Ace");
    assert!(text.contains("don't talk"));

    // jump converge -> stop -> jump reunion -> scene file from top.
    runner.advance_say().unwrap();
    let reunion = runner.run().unwrap();
    assert_eq!(runner.scene_id(), "reunion");
    assert!(reunion
        .staged
        .contains(&StageCommand::Stop("music_morning".to_string())));
    assert!(reunion.staged.contains(&bg("school_gate")));
    let (speaker, text) = say_text(reunion.wait.as_ref().unwrap());
    assert_eq!(speaker, "Narrator");
    assert!(text.contains("The gate again"));
}

#[test]
fn set_mutates_state_and_interpolates() {
    let pack = test_pack(
        &[("scene", "set mood = \"calm\"\nAce: Feeling {mood} today.\n")],
        HashMap::from([("mood".to_string(), StateValue::Str("low".to_string()))]),
    );
    // The fixture scene declares no labels.
    assert_eq!(pack.scenes["scene"].labels.len(), 0);

    let mut runner = ScriptRunner::new(pack);
    let outcome = runner.run().unwrap();
    let (_, text) = say_text(outcome.wait.as_ref().unwrap());
    assert_eq!(text, "Feeling calm today.");
    assert_eq!(runner.state()["mood"], StateValue::Str("calm".to_string()));
}

#[test]
fn decision_parks_and_resolves_to_action_label() {
    let mut runner = ScriptRunner::new(demo_pack());
    drive_to_decision(&mut runner);

    match runner.wait() {
        Some(Wait::Decision {
            npc_id,
            question,
            prefix,
        }) => {
            assert_eq!(npc_id, "ace");
            assert_eq!(question, "greet");
            assert_eq!(prefix, "reply");
        }
        other => panic!("expected a decision wait, got {other:?}"),
    }

    runner.resolve_decision("warm").unwrap();
    let landed = runner.run().unwrap();
    assert_eq!(
        landed.staged,
        vec![StageCommand::Sprite {
            npc_id: "ace".to_string(),
            pose: "happy".to_string(),
            position: None,
        }]
    );
    let (speaker, text) = say_text(landed.wait.as_ref().unwrap());
    assert_eq!(speaker, "Ace");
    assert!(text.contains("You came back!"));
}

#[test]
fn fallback_action_lands_on_fallback_label() {
    use crate::decision::{resolve_or_fallback, DecisionError};

    let pack = demo_pack();
    let config = pack.npcs["ace"].decisions["greet"].clone();
    let resolved = resolve_or_fallback(&config, Err(DecisionError::Http));
    assert_eq!(resolved.action, "cold");

    let mut runner = ScriptRunner::new(demo_pack());
    drive_to_decision(&mut runner);
    runner.resolve_decision(&resolved.action).unwrap();

    let landed = runner.run().unwrap();
    let (speaker, text) = say_text(landed.wait.as_ref().unwrap());
    assert_eq!(speaker, "Ace");
    assert!(text.contains("It's you."));
}

#[test]
fn noul_decision_lands_on_the_boolean_label() {
    use crate::content::{Criteria, DecisionConfig, Fallback, Npc, QuestionType};
    use crate::decision::decision_from_body;

    let scene = "decide ace.is_hostile -> want\nlabel want.true\nNarrator: True.\nlabel want.false\nNarrator: False.\n";
    let mut pack = test_pack(
        &[("scene", scene)],
        HashMap::from([("met_ace".to_string(), StateValue::Bool(true))]),
    );
    let config = DecisionConfig {
        question_type: QuestionType::Noul,
        instructions: "Is the player hostile?".to_string(),
        state_keys: vec!["met_ace".to_string()],
        criteria: Criteria::Noul(Some(HashMap::from([
            ("true".to_string(), "Hostile.".to_string()),
            ("false".to_string(), "Not hostile.".to_string()),
        ]))),
        fallback: Fallback::Bool(false),
    };
    pack.npcs.insert(
        "ace".to_string(),
        Npc {
            id: "ace".to_string(),
            name: "Ace".to_string(),
            model: None,
            decisions: HashMap::from([("is_hostile".to_string(), config.clone())]),
        },
    );

    let mut runner = ScriptRunner::new(pack);
    assert!(matches!(
        runner.run().unwrap().wait,
        Some(Wait::Decision { .. })
    ));

    let body = r#"{ "model": "m", "answers": { "is_hostile": { "type": "noul", "noul": 0.9 } } }"#;
    let decision = decision_from_body(body, "is_hostile", &config).unwrap();
    runner.resolve_decision(&decision.action).unwrap();

    let landed = runner.run().unwrap();
    assert_eq!(say_text(landed.wait.as_ref().unwrap()).1, "True.");
}

#[test]
fn score_decision_lands_on_the_probability_index() {
    use crate::content::{Criteria, DecisionConfig, Fallback, Npc, QuestionType};
    use crate::decision::decision_from_body;

    let scene = "decide ace.trust -> want\nlabel want.0\nNarrator: None.\nlabel want.1\nNarrator: Some.\nlabel want.2\nNarrator: All.\n";
    let mut pack = test_pack(
        &[("scene", scene)],
        HashMap::from([("met_ace".to_string(), StateValue::Bool(true))]),
    );
    let config = DecisionConfig {
        question_type: QuestionType::Score,
        instructions: "How much does Ace trust the player?".to_string(),
        state_keys: vec!["met_ace".to_string()],
        criteria: Criteria::Score(vec![
            "No trust.".to_string(),
            "Some trust.".to_string(),
            "Complete trust.".to_string(),
        ]),
        fallback: Fallback::Index(0),
    };
    pack.npcs.insert(
        "ace".to_string(),
        Npc {
            id: "ace".to_string(),
            name: "Ace".to_string(),
            model: None,
            decisions: HashMap::from([("trust".to_string(), config.clone())]),
        },
    );

    let mut runner = ScriptRunner::new(pack);
    assert!(matches!(
        runner.run().unwrap().wait,
        Some(Wait::Decision { .. })
    ));

    let body = r#"{ "model": "m", "answers": { "trust": { "type": "score", "score": 1.2, "probabilities": { "0": 0.1, "1": 0.2, "2": 0.7 } } } }"#;
    let decision = decision_from_body(body, "trust", &config).unwrap();
    runner.resolve_decision(&decision.action).unwrap();

    let landed = runner.run().unwrap();
    assert_eq!(say_text(landed.wait.as_ref().unwrap()).1, "All.");
}

#[test]
fn unknown_action_label_is_an_error_and_keeps_the_wait() {
    let mut runner = ScriptRunner::new(demo_pack());
    drive_to_decision(&mut runner);
    let err = runner.resolve_decision("purple").unwrap_err();
    assert!(matches!(err, RunnerError::UnknownActionLabel { .. }));
    // Still parked: a caller can retry with the fallback.
    assert!(matches!(runner.wait(), Some(Wait::Decision { .. })));
}

#[test]
fn choice_index_out_of_range_is_an_error() {
    let mut runner = ScriptRunner::new(demo_pack());
    runner.run().unwrap();
    runner.advance_say().unwrap();
    runner.run().unwrap();
    runner.advance_say().unwrap();
    runner.run().unwrap();
    assert_eq!(
        runner.choose(9).unwrap_err(),
        RunnerError::BadChoice { index: 9, len: 2 }
    );
}

#[test]
fn a_bg_with_carries_its_transition_name_as_a_playback_cue_only() {
    let pack = test_pack(
        &[("scene", "bg gate with fade\nbg hall\nNarrator: Hi.\n")],
        HashMap::new(),
    );
    let mut runner = ScriptRunner::new(pack);
    let outcome = runner.run().unwrap();
    assert_eq!(
        outcome.staged,
        vec![
            StageCommand::Bg {
                id: "gate".to_string(),
                transition: Some("fade".to_string()),
            },
            bg("hall"),
        ]
    );
    let mut staging = crate::save::StagingState::default();
    staging.apply_all(&outcome.staged);
    assert_eq!(
        staging.background.as_deref(),
        Some("hall"),
        "the snapshot keeps only the background id, never the transition"
    );
}
