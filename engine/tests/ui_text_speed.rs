//! The manifest's suggested text speed (sounds and speaker style spec §8): the
//! five ladder steps a plugin may name, and the `ui.parse` every other value is.
//!
//! Each case loads through [`ui::load_from`] with a memory source, so it runs the
//! one pass the check, the boot and the export run.

use unmei_engine::ui::{self, PluginOutcome, TextSpeed};

/// The five steps, spelled as the spec's §8 spells them, in ladder order.
const STEPS: [(&str, TextSpeed); 5] = [
    ("instant", TextSpeed::Instant),
    ("fast", TextSpeed::Fast),
    ("normal", TextSpeed::Normal),
    ("slow", TextSpeed::Slow),
    ("slowest", TextSpeed::Slowest),
];

/// One plugin folder holding `manifest` and nothing else.
fn load(manifest: &str) -> PluginOutcome {
    let files = vec![("plugin.ron".to_string(), manifest.as_bytes().to_vec())];
    ui::load_from(&ui::MemorySource::new(&ui::FOLDER, files))
}

/// `(file, path, rule)` for each finding.
fn reported(outcome: &PluginOutcome) -> Vec<(String, String, String)> {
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

fn messages(outcome: &PluginOutcome) -> String {
    outcome
        .findings()
        .iter()
        .map(|finding| finding.message.as_str())
        .collect::<Vec<_>>()
        .join(" | ")
}

/// A plugin that names no step keeps the player's own speed: the field is
/// optional and suggests nothing (spec §14 rule 1).
#[test]
fn a_manifest_that_names_no_step_suggests_none() {
    let outcome = load("(format_version: 1, name: \"Test\")");
    let Some(plugin) = outcome.plugin() else {
        panic!("a manifest alone loads: {}", messages(&outcome));
    };
    assert_eq!(plugin.manifest.text_speed, None);
    assert_eq!(reported(&outcome), []);
}

/// Each of the five steps resolves to its own value.
#[test]
fn every_step_the_spec_names_is_read() {
    for (authored, step) in STEPS {
        let outcome = load(&format!("(format_version: 1, text_speed: \"{authored}\")"));
        let Some(plugin) = outcome.plugin() else {
            panic!("`{authored}` loads: {}", messages(&outcome));
        };
        assert_eq!(plugin.manifest.text_speed, Some(step), "`{authored}`");
        assert_eq!(reported(&outcome), [], "`{authored}` finds nothing");
    }
}

/// Any other value is `ui.parse` at the manifest's own field, and the message
/// names the spelling the author wrote and the five steps.
#[test]
fn a_step_the_format_does_not_name_is_ui_parse_at_the_field() {
    let outcome = load("(format_version: 1, text_speed: \"brisk\")");
    assert_eq!(
        reported(&outcome),
        [(
            "ui/plugin.ron".to_string(),
            "text_speed".to_string(),
            "ui.parse".to_string()
        )]
    );
    let message = messages(&outcome);
    assert!(
        message.contains("brisk"),
        "the message names the author's spelling: {message}"
    );
    for (authored, _) in STEPS {
        assert!(
            message.contains(authored),
            "the message names `{authored}`: {message}"
        );
    }
}

/// The format authors a string, so a value of another type fails the same way.
#[test]
fn a_step_that_is_not_a_string_is_ui_parse_at_the_field() {
    let outcome = load("(format_version: 1, text_speed: 2)");
    assert_eq!(
        reported(&outcome),
        [(
            "ui/plugin.ron".to_string(),
            "text_speed".to_string(),
            "ui.parse".to_string()
        )]
    );
}
