//! The stage plugin's `effects` map and the script's `fx` checks (stage plugin
//! spec §8, §10, §11, §13): the two track kinds, the colour-layer form, the
//! rest and flash rules, the caps, the `stage.fx.*` findings and the cue's
//! way through the parser, runner and save state.

use std::collections::HashMap;
use std::path::PathBuf;

use unmei_engine::content::{Manifest, Pack};
use unmei_engine::finding::{rules, Finding, Location, Severity};
use unmei_engine::motion::{Easing, Keyframe};
use unmei_engine::parser::Parser;
use unmei_engine::save::StagingState;
use unmei_engine::stage::{self, EffectKind, StageOutcome};
use unmei_engine::{Line, StageCommand};

fn stage_ron(extra: &str) -> String {
    format!(
        "(\n    format_version: 1,\n    positions: {{\n        \"far_left\": (x: -480.0, y: -120.0, scale: 1.0, layer: 0),\n        \"left\": (x: -240.0, y: -120.0, scale: 1.0, layer: 0),\n        \"center\": (x: 0.0, y: -120.0, scale: 1.0, layer: 0),\n        \"right\": (x: 240.0, y: -120.0, scale: 1.0, layer: 0),\n        \"far_right\": (x: 480.0, y: -120.0, scale: 1.0, layer: 0),\n    }},\n    auto: (spacing: 240.0, y: -120.0, scale: 1.0, layer: 0),\n    {extra}\n)"
    )
}

fn load_effects(effects: &str) -> StageOutcome {
    let text = stage_ron(&format!("effects: {effects},"));
    stage::load_from(&stage::MemorySource::from_text(
        &stage::FOLDER,
        &[("stage.ron", text.as_str())],
    ))
}

fn findings(outcome: &StageOutcome) -> Vec<(String, String, String)> {
    outcome
        .findings()
        .iter()
        .map(|finding| {
            (
                finding.file.clone(),
                finding.path.to_string(),
                finding.rule.clone(),
            )
        })
        .collect()
}

fn only_rule(outcome: &StageOutcome) -> Vec<String> {
    findings(outcome)
        .into_iter()
        .map(|(_, path, rule)| format!("{path}: {rule}"))
        .collect()
}

fn pack(scene: &str) -> Pack {
    let parsed = Parser::new("main.unmei")
        .parse("main", scene)
        .expect("the test scene parses");
    Pack {
        manifest: Manifest {
            name: "test".into(),
            entry: "main".into(),
            language: "en-US".to_string(),
            tagline: None,
            title_backdrop: None,
            scenes: Vec::new(),
        },
        state: HashMap::new(),
        scenes: HashMap::from([("main".to_string(), parsed)]),
        npcs: HashMap::new(),
        root: PathBuf::from("."),
    }
}

#[test]
fn stage_and_sprite_effects_parse_with_the_shared_keyframe_fields() {
    let outcome = load_effects(
        r#"{
            "shake": (
                kind: "stage",
                duration_ms: 400,
                easing: "linear",
                keyframes: [(x: 12.0, y: -4.0), (x: -12.0), ()],
            ),
            "flash": (
                kind: "stage",
                color: (r: 1.0, g: 1.0, b: 1.0, a: 0.8),
                duration_ms: 400,
                easing: "ease-in-out",
                keyframes: [(opacity: 0.0), ()],
            ),
            "punch": (
                kind: "sprite",
                duration_ms: 200,
                easing: "linear",
                keyframes: [(scale: 1.1), ()],
            ),
        }"#,
    );
    assert_eq!(findings(&outcome), []);
    let stage = outcome.stage().expect("the effects load");
    let shake = stage.effects.get("shake").expect("shake is defined");
    assert_eq!(shake.kind, EffectKind::Stage);
    assert_eq!(shake.color, None);
    assert_eq!(shake.track.as_ref().expect("a track").duration_ms, 400);
    assert_eq!(
        shake.track.as_ref().expect("a track").easing,
        Easing::Linear
    );
    assert_eq!(
        shake.track.as_ref().expect("a track").keyframes,
        [
            Keyframe {
                x: 12.0,
                y: -4.0,
                ..Keyframe::REST
            },
            Keyframe {
                x: -12.0,
                ..Keyframe::REST
            },
            Keyframe::REST,
        ]
    );
    let flash = stage.effects.get("flash").expect("flash is defined");
    assert_eq!(flash.kind, EffectKind::Stage);
    let color = flash.color.expect("the colour layer is selected");
    assert_eq!((color.r, color.g, color.b, color.a), (1.0, 1.0, 1.0, 0.8));
    assert_eq!(
        flash.track.as_ref().expect("a track").easing,
        Easing::EaseInOut
    );
    let punch = stage.effects.get("punch").expect("punch is defined");
    assert_eq!(punch.kind, EffectKind::Sprite);
    assert_eq!(
        punch.track.as_ref().expect("a track").keyframes[0].scale,
        1.1
    );
    assert_eq!(stage.effects.len(), 3);
    assert_eq!(stage.effects.ids().count(), 3);
    assert_eq!(stage.effects.iter().count(), 3);
}

#[test]
fn the_reference_stage_defines_no_effects() {
    assert!(stage::Stage::reference().effects.is_empty());
}

#[test]
fn a_plugin_without_effects_has_none() {
    let text = stage_ron("");
    let outcome = stage::load_from(&stage::MemorySource::from_text(
        &stage::FOLDER,
        &[("stage.ron", text.as_str())],
    ));
    assert_eq!(findings(&outcome), []);
    assert!(outcome.stage().expect("loads").effects.is_empty());
}

#[test]
fn every_effect_track_must_end_at_rest() {
    for kind in ["stage", "sprite"] {
        let outcome = load_effects(&format!(
            r#"{{ "wobble": (kind: "{kind}", duration_ms: 400, easing: "linear", keyframes: [(opacity: 0.5)]) }}"#
        ));
        assert_eq!(
            only_rule(&outcome),
            ["effects.wobble: stage.motion.rest".to_string()],
            "{kind}"
        );
        assert!(
            outcome.stage().is_none(),
            "a failed effect fails the plugin"
        );
    }
}

#[test]
fn more_than_three_flashes_a_second_in_an_effect_is_stage_motion_flash() {
    let outcome = load_effects(
        r#"{
            "strobe": (
                kind: "stage",
                duration_ms: 1000,
                easing: "linear",
                keyframes: [
                    (opacity: 1.0), (opacity: 0.0), (opacity: 1.0), (opacity: 0.0),
                    (opacity: 1.0), (opacity: 0.0), (opacity: 1.0), (opacity: 0.0),
                    (opacity: 1.0),
                ],
            ),
        }"#,
    );
    assert_eq!(
        only_rule(&outcome),
        ["effects.strobe: stage.motion.flash".to_string()]
    );
}

#[test]
fn an_effect_over_the_keyframe_or_duration_cap_is_stage_cap() {
    let frames = vec!["(x: 1.0)"; 65].join(", ");
    let outcome = load_effects(&format!(
        r#"{{ "long": (kind: "stage", duration_ms: 400, easing: "linear", keyframes: [{frames}, ()]) }}"#
    ));
    assert_eq!(only_rule(&outcome), ["effects.long: stage.cap".to_string()]);

    let outcome = load_effects(
        r#"{ "slow": (kind: "stage", duration_ms: 10001, easing: "linear", keyframes: [(), ()]) }"#,
    );
    assert_eq!(only_rule(&outcome), ["effects.slow: stage.cap".to_string()]);
}

#[test]
fn the_effects_entry_cap_passes_at_the_limit_and_fails_one_over() {
    let entries = |count: usize| {
        (0..count)
            .map(|index| {
                format!(
                    r#""fx{index}": (kind: "stage", duration_ms: 100, easing: "linear", keyframes: [(), ()])"#
                )
            })
            .collect::<Vec<_>>()
            .join(",\n")
    };
    let at_limit = load_effects(&format!("{{\n{}\n}}", entries(64)));
    assert_eq!(findings(&at_limit), []);
    assert_eq!(at_limit.stage().expect("loads").effects.len(), 64);

    let over = load_effects(&format!("{{\n{}\n}}", entries(65)));
    assert_eq!(only_rule(&over), ["effects: stage.cap".to_string()]);
}

#[test]
fn an_unknown_kind_missing_kind_and_bad_colour_are_stage_parse() {
    for (effects, field) in [
        (
            r#"{ "a": (kind: "wipe", duration_ms: 100, easing: "linear", keyframes: [(), ()]) }"#,
            "effects.a.kind",
        ),
        (
            r#"{ "a": (duration_ms: 100, easing: "linear", keyframes: [(), ()]) }"#,
            "effects.a.kind",
        ),
        (
            r#"{ "a": (kind: "sprite", color: (r: 1.0, g: 1.0, b: 1.0, a: 1.0), duration_ms: 100, easing: "linear", keyframes: [(), ()]) }"#,
            "effects.a.color",
        ),
        (
            r#"{ "a": (kind: "stage", color: (r: 2.0, g: 1.0, b: 1.0, a: 1.0), duration_ms: 100, easing: "linear", keyframes: [(), ()]) }"#,
            "effects.a.color.r",
        ),
        (
            r#"{ "a": (kind: "stage", extra: 1.0, duration_ms: 100, easing: "linear", keyframes: [(), ()]) }"#,
            "effects.a.extra",
        ),
    ] {
        let outcome = load_effects(effects);
        assert_eq!(
            only_rule(&outcome),
            [format!("{field}: stage.parse")],
            "{effects}"
        );
    }
}

#[test]
fn the_colour_layer_is_invisible_at_rest_and_fully_shown_at_zero_opacity() {
    let outcome = load_effects(
        r#"{ "flash": (kind: "stage", color: (r: 0.5, g: 0.25, b: 0.125, a: 0.8), duration_ms: 400, easing: "linear", keyframes: [(opacity: 0.0), ()]) }"#,
    );
    let color = outcome
        .stage()
        .expect("loads")
        .effects
        .get("flash")
        .and_then(|effect| effect.color)
        .expect("the colour layer is selected");
    assert_eq!(
        stage::color_layer_alpha(color, Keyframe::REST),
        0.0,
        "the neutral keyframe draws nothing"
    );
    let shown = Keyframe {
        opacity: 0.0,
        ..Keyframe::REST
    };
    assert!((stage::color_layer_alpha(color, shown) - 0.8).abs() < 1e-6);
}

fn stage_with_effects() -> unmei_engine::stage::Stage {
    let outcome = load_effects(
        r#"{
            "shake": (kind: "stage", duration_ms: 400, easing: "linear", keyframes: [(x: 8.0), ()]),
            "punch": (kind: "sprite", duration_ms: 200, easing: "linear", keyframes: [(scale: 1.1), ()]),
        }"#,
    );
    outcome.stage().expect("the effects load").clone()
}

#[test]
fn an_unknown_effect_name_is_stage_fx_unknown_with_or_without_a_plugin() {
    let loaded = stage_with_effects();
    let with_plugin = stage::fx_findings(&pack("sprite ace neutral\nfx miss\n"), Some(&loaded));
    assert_eq!(with_plugin.len(), 1, "{with_plugin:?}");
    assert_eq!(with_plugin[0].rule, rules::STAGE_FX_UNKNOWN);
    assert_eq!(with_plugin[0].severity, Severity::Error);
    assert_eq!(with_plugin[0].path, Location::Line(2));

    let no_plugin = stage::fx_findings(&pack("fx shake\nfx punch ace\n"), None);
    assert_eq!(no_plugin.len(), 2, "{no_plugin:?}");
    assert!(no_plugin
        .iter()
        .all(|finding| finding.rule == rules::STAGE_FX_UNKNOWN));
}

#[test]
fn a_missing_or_extra_npc_argument_is_stage_fx_target() {
    let loaded = stage_with_effects();
    let findings = stage::fx_findings(
        &pack("sprite ace neutral\nfx shake ace\nfx punch\nfx punch ace mira\n"),
        Some(&loaded),
    );
    assert_eq!(findings.len(), 3, "{findings:?}");
    for (finding, line) in findings.iter().zip([2, 3, 4]) {
        assert_eq!(finding.rule, rules::STAGE_FX_TARGET);
        assert_eq!(finding.severity, Severity::Error);
        assert_eq!(finding.path, Location::Line(line));
    }
}

#[test]
fn a_sprite_effect_on_an_npc_not_on_stage_in_the_run_warns() {
    let loaded = stage_with_effects();
    let findings = stage::fx_findings(
        &pack(
            "sprite ace neutral\nfx punch ace\nfx punch mira\nhide ace\nfx punch ace\nhide all\nfx punch ace\nlabel again\nfx punch ace\n",
        ),
        Some(&loaded),
    );
    let lines: Vec<usize> = findings
        .iter()
        .map(|finding| finding.path.line().expect("a line finding"))
        .collect();
    assert_eq!(lines, [3, 5, 7, 9], "{findings:?}");
    assert!(findings.iter().all(|finding| {
        finding.rule == rules::STAGE_FX_TARGET && finding.severity == Severity::Warning
    }));
}

#[test]
fn a_sprite_fx_breaks_the_on_stage_run_like_a_label_or_choice() {
    let loaded = stage_with_effects();
    for breaker in [
        "label next",
        "jump next",
        "if met\nelse\nendif",
        "choice\n  \"Go\" -> next\nend",
    ] {
        let findings = stage::fx_findings(
            &pack(&format!("sprite ace neutral\n{breaker}\nfx punch ace\n")),
            Some(&loaded),
        );
        let warnings: Vec<&Finding> = findings
            .iter()
            .filter(|finding| finding.severity == Severity::Warning)
            .collect();
        assert_eq!(warnings.len(), 1, "{breaker}: {findings:?}");
    }
}

#[test]
fn fx_lines_parse_their_name_arguments_and_malformed_ids() {
    let scene = Parser::new("test.unmei")
        .parse("test", "fx shake\nfx punch ace\nfx punch ace mira\n")
        .expect("the fx lines parse");
    assert_eq!(
        scene.lines[0],
        Line::Fx {
            name: "shake".into(),
            args: vec![],
        }
    );
    assert_eq!(
        scene.lines[1],
        Line::Fx {
            name: "punch".into(),
            args: vec!["ace".into()],
        }
    );
    assert_eq!(
        scene.lines[2],
        Line::Fx {
            name: "punch".into(),
            args: vec!["ace".into(), "mira".into()],
        }
    );

    for bad in ["fx\n", "fx Shake\n", "fx shake Ace\n", "fx shake ace-two\n"] {
        let error = Parser::new("test.unmei")
            .parse("test", bad)
            .expect_err("a malformed fx line is a syntax error");
        assert_eq!(error.rule, rules::PACK_SCENE_SYNTAX, "{bad}: {error}");
    }
}

#[test]
fn the_runner_stages_an_fx_cue_and_no_save_state_stores_it() {
    let mut pack = pack("fx shake\nfx punch ace\nNarrator: One.\nNarrator: Two.\n");
    pack.npcs.clear();
    let mut runner = unmei_engine::ScriptRunner::new(pack);
    let first = runner.run().expect("parks on the first say");
    assert_eq!(
        first.staged,
        vec![
            StageCommand::Fx {
                name: "shake".into(),
                args: vec![],
            },
            StageCommand::Fx {
                name: "punch".into(),
                args: vec!["ace".into()],
            },
        ]
    );
    let mut staging = StagingState::default();
    staging.apply_all(&first.staged);
    assert_eq!(
        staging,
        StagingState::default(),
        "an fx cue leaves no staging a save could replay"
    );
    runner.advance_say().expect("advances");
    let second = runner.run().expect("parks on the second say");
    assert!(second.staged.is_empty());
}

const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];

fn load_stage(extra: &str) -> StageOutcome {
    let text = stage_ron(extra);
    stage::load_from(&stage::MemorySource::new(
        &stage::FOLDER,
        vec![
            ("stage.ron".to_string(), text.into_bytes()),
            ("rain.png".to_string(), PNG.to_vec()),
        ],
    ))
}

fn toggle_stage() -> unmei_engine::stage::Stage {
    let outcome = load_stage(
        r#"
    looks: {
        "sepia": (saturation: 0.3, vignette: 0.4),
        "night": (brightness: 0.6),
    },
    ambients: {
        "rain": (image: "rain.png", period_ms: 800, easing: "linear", keyframes: [(opacity: 0.5), ()]),
    },
    effects: {
        "rain_on": (kind: "ambient_on", ambient: "rain"),
        "rain_off": (kind: "ambient_off", ambient: "rain"),
        "sepia_on": (kind: "look_on", look: "sepia"),
        "night_on": (kind: "look_on", look: "night"),
        "look_off": (kind: "look_off"),
    },"#,
    );
    outcome.stage().expect("the toggle effects load").clone()
}

/// Spec §8, rule 15: the four toggle kinds parse their target, reject unknown
/// targets and take no track field.
#[test]
fn the_toggle_effect_kinds_parse_and_validate_their_targets() {
    let outcome = load_stage(
        r#"
    looks: { "sepia": (saturation: 0.3) },
    ambients: { "rain": (image: "rain.png", period_ms: 800, easing: "linear", keyframes: [()]) },
    effects: {
        "rain_on": (kind: "ambient_on", ambient: "rain"),
        "rain_off": (kind: "ambient_off", ambient: "rain"),
        "sepia_on": (kind: "look_on", look: "sepia"),
        "look_off": (kind: "look_off"),
    },"#,
    );
    assert_eq!(findings(&outcome), []);
    let stage = outcome.stage().expect("the effects load");
    assert_eq!(
        stage.effects.get("rain_on").map(|effect| &effect.kind),
        Some(&EffectKind::AmbientOn {
            name: "rain".into()
        })
    );
    assert_eq!(
        stage.effects.get("rain_off").map(|effect| &effect.kind),
        Some(&EffectKind::AmbientOff {
            name: "rain".into()
        })
    );
    assert_eq!(
        stage.effects.get("sepia_on").map(|effect| &effect.kind),
        Some(&EffectKind::LookOn {
            name: "sepia".into()
        })
    );
    assert_eq!(
        stage.effects.get("look_off").map(|effect| &effect.kind),
        Some(&EffectKind::LookOff)
    );
    assert!(stage
        .effects
        .get("rain_on")
        .is_some_and(|effect| effect.track.is_none()));

    for (effects, field) in [
        (
            r#"{ "a": (kind: "ambient_on", ambient: "snow") }"#,
            "effects.a.ambient",
        ),
        (r#"{ "a": (kind: "ambient_on") }"#, "effects.a.ambient"),
        (
            r#"{ "a": (kind: "look_on", look: "dusk") }"#,
            "effects.a.look",
        ),
        (
            r#"{ "a": (kind: "look_off", look: "sepia") }"#,
            "effects.a.look",
        ),
        (
            r#"{ "a": (kind: "look_on", look: "sepia", duration_ms: 100) }"#,
            "effects.a.duration_ms",
        ),
    ] {
        let extra = format!(
            r#"looks: {{ "sepia": (saturation: 0.3) }},
    ambients: {{ "rain": (image: "rain.png", period_ms: 800, easing: "linear", keyframes: [()]) }},
    effects: {effects},"#
        );
        let outcome = load_stage(&extra);
        assert_eq!(
            only_rule(&outcome),
            [format!("{field}: stage.parse")],
            "{effects}"
        );
    }
}

/// Spec §8, rule 15: the four toggle kinds take zero NPC arguments, like a
/// `stage` effect, and a wrong arity is `stage.fx.target`.
#[test]
fn the_toggle_effects_take_no_npc_argument() {
    let loaded = toggle_stage();
    let findings = stage::fx_findings(
        &pack("fx rain_on\nfx rain_on ace\nfx look_off mira\nfx sepia_on\n"),
        Some(&loaded),
    );
    assert_eq!(findings.len(), 2, "{findings:?}");
    for (finding, line) in findings.iter().zip([2, 3]) {
        assert_eq!(finding.rule, rules::STAGE_FX_TARGET);
        assert_eq!(finding.severity, Severity::Error);
        assert_eq!(finding.path, Location::Line(line));
    }
}

/// Spec §8, §9, rule 15: `ambient_on` adds to the toggled set, `ambient_off`
/// removes it, `look_on` sets the active look replacing any, and `look_off`
/// clears it. A track effect leaves none of it behind, and the reference stage
/// defines no effect so nothing changes.
#[test]
fn the_toggle_effects_change_the_saved_ambient_set_and_active_look() {
    let stage = toggle_stage();
    let cue = |name: &str, args: Vec<&str>| StageCommand::Fx {
        name: name.into(),
        args: args.into_iter().map(str::to_string).collect(),
    };
    let mut staging = StagingState::default();
    staging.apply_with(&stage, &[cue("rain_on", vec![])]);
    assert!(staging.ambients.contains("rain"));
    assert_eq!(staging.look, None);

    staging.apply_with(&stage, &[cue("sepia_on", vec![])]);
    assert_eq!(staging.look.as_deref(), Some("sepia"));
    staging.apply_with(&stage, &[cue("night_on", vec![])]);
    assert_eq!(
        staging.look.as_deref(),
        Some("night"),
        "a new look replaces the active one"
    );

    staging.apply_with(&stage, &[cue("rain_off", vec![])]);
    assert!(!staging.ambients.contains("rain"));
    staging.apply_with(&stage, &[cue("look_off", vec![])]);
    assert_eq!(staging.look, None);

    let mut reference = StagingState::default();
    reference.apply_with(
        &unmei_engine::stage::Stage::reference(),
        &[cue("rain_on", vec![])],
    );
    assert_eq!(
        reference,
        StagingState::default(),
        "the reference stage defines no effect"
    );
}

/// Spec §4, rule 8: the toggled ambients and active look survive a save round
/// trip and a save naming ones the current plugin lacks loads without them.
#[test]
fn a_save_keeps_the_toggled_ambients_and_look_and_a_load_drops_unknown_names() {
    let stage = toggle_stage();
    let runner = unmei_engine::ScriptRunner::new(pack("Narrator: One.\n"));
    let mut staging = StagingState::default();
    staging.apply_with(
        &stage,
        &[
            StageCommand::Fx {
                name: "rain_on".into(),
                args: vec![],
            },
            StageCommand::Fx {
                name: "sepia_on".into(),
                args: vec![],
            },
        ],
    );
    let save = unmei_engine::save::SaveFile::capture(&runner, &staging);
    assert_eq!(save.version, unmei_engine::save::SAVE_VERSION);
    let text = save.to_ron().expect("the save encodes");
    let decoded = unmei_engine::save::SaveFile::from_ron(&text).expect("the save decodes");
    assert_eq!(decoded.staging, staging);
    assert!(decoded.staging.ambients.contains("rain"));
    assert_eq!(decoded.staging.look.as_deref(), Some("sepia"));

    let mut restored = decoded.staging.clone();
    assert!(restored.drop_unknown_names(&stage).is_empty());
    assert_eq!(restored, staging);

    let mut foreign = staging.clone();
    foreign.ambients.insert("snow".into());
    foreign.look = Some("dusk".into());
    let dropped = foreign.drop_unknown_names(&stage);
    assert_eq!(dropped.ambients, ["snow".to_string()]);
    assert_eq!(dropped.look.as_deref(), Some("dusk"));
    assert!(foreign.ambients.contains("rain"), "a known ambient stays");
    assert_eq!(foreign.look, None);

    let mut reference = staging.clone();
    let dropped = reference.drop_unknown_names(&unmei_engine::stage::Stage::reference());
    assert_eq!(dropped.ambients, ["rain".to_string()]);
    assert_eq!(dropped.look.as_deref(), Some("sepia"));
    assert_eq!(reference, StagingState::default());
}
