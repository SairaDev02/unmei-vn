//! The pack's look failed to load: the boot drops the whole plugin and the
//! player is told, on every launch (ui-plugin spec §10).
//!
//! The judgement is made before the app exists — §8's static rules and §9's
//! layout rules over the title states, through [`crate::layout`] — because the
//! first frame must already draw the look in force. `main` inserts the
//! [`PluginFailure`] it found, the renderer reads the same decision from
//! [`RuntimeConfig`](crate::RuntimeConfig), and the startup system below writes
//! row 27's one log line and its Notice through the funnel, so the text, the
//! level and the surface stay the inventory's.
//!
//! A preview take draws the reference look without reporting here: the preview
//! reports the findings itself, and a take's frames must not carry a Notice
//! whose clock the wall clock decides (spec §12).

use bevy::prelude::*;
use unmei_engine::finding::Severity;
use unmei_engine::Finding;

use super::{Failure, FailureRow, Failures};

/// The findings that dropped the pack's plugin, kept whole for the log line.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct PluginFailure {
    findings: Vec<Finding>,
}

impl PluginFailure {
    /// The failure a plugin's findings add up to: `None` while every one is a
    /// warning, because a plugin that draws over its own art is warned about
    /// and still drawn (spec §9).
    pub fn of(findings: Vec<Finding>) -> Option<Self> {
        findings
            .iter()
            .any(|finding| finding.severity == Severity::Error)
            .then_some(Self { findings })
    }

    pub fn findings(&self) -> &[Finding] {
        &self.findings
    }

    /// The findings that failed it: the errors alone, without the warnings that
    /// ride along (spec §9 keeps those warnings even for a plugin that fails).
    pub fn errors(&self) -> Vec<Finding> {
        self.findings
            .iter()
            .filter(|finding| finding.severity == Severity::Error)
            .cloned()
            .collect()
    }

    /// The machine detail of row 27's one line: every finding with its rule, so
    /// the log names the rule that dropped the plugin.
    pub fn detail(&self) -> String {
        self.findings
            .iter()
            .map(|finding| format!("{finding} [{}]", finding.rule))
            .collect::<Vec<String>>()
            .join("; ")
    }
}

/// Report a dropped plugin once: row 27's log line and its Notice. The line
/// starts with the Notice's own text (spec §10).
pub(crate) fn report_plugin_failure(failure: Option<Res<PluginFailure>>, mut failures: Failures) {
    if let Some(failure) = failure {
        failures.report(Failure::new(FailureRow::PluginFailed, failure.detail()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use unmei_engine::finding::rules;
    use unmei_engine::Location;

    fn finding(severity: Severity, rule: &str) -> Finding {
        let mut finding = Finding::new(
            "ui/surfaces/title.ron",
            Location::Field("x".to_string()),
            rule,
            "boom",
        );
        finding.severity = severity;
        finding
    }

    #[test]
    fn an_error_fails_the_plugin_and_a_warning_does_not() {
        assert!(PluginFailure::of(vec![]).is_none());
        assert!(
            PluginFailure::of(vec![finding(Severity::Warning, rules::UI_CONTRAST_UNKNOWN)])
                .is_none()
        );
        let failed = PluginFailure::of(vec![
            finding(Severity::Warning, rules::UI_CONTRAST_UNKNOWN),
            finding(Severity::Error, rules::UI_LAYOUT_OUTSIDE),
        ])
        .expect("one error drops the plugin");
        assert_eq!(failed.findings().len(), 2, "the warnings ride along");
    }

    #[test]
    fn the_detail_names_every_finding_and_its_rule() {
        let failed = PluginFailure::of(vec![
            finding(Severity::Error, rules::UI_LAYOUT_OUTSIDE),
            finding(Severity::Error, rules::UI_TEXT_SIZE),
        ])
        .expect("two errors");
        assert_eq!(
            failed.detail(),
            "ui/surfaces/title.ron: x: boom [ui.layout.outside]; \
             ui/surfaces/title.ron: x: boom [ui.text.size]"
        );
    }
}
