//! The output shapes and exit codes every Keiko mode shares (spec §10).
//!
//! A finding is the pack check's C3 shape — `file`, `path`, `rule`, `message` —
//! so one parser handles a check's findings and a take's alike.

use serde_json::{json, Value};

use super::finding::{Finding, Location};
use super::observe::Observation;
use crate::launch::Format;

/// The exit code a run returns.
pub const PASS: u8 = 0;
pub const FAIL: u8 = 1;
pub const USAGE: u8 = 2;

/// One case's outcome, for the take document.
pub struct CaseRun {
    pub case: String,
    pub result: Result<(), Finding>,
    pub observation: Observation,
    pub live: bool,
    /// The kept sandbox folder, when `--keep` was given.
    pub kept: Option<std::path::PathBuf>,
}

impl CaseRun {
    /// The case's take object.
    pub fn to_json(&self) -> Value {
        json!({
            "case": self.case,
            "result": if self.result.is_ok() { "pass" } else { "fail" },
            "live": self.live,
            "failure": self.result.as_ref().err().map(finding_json),
            "observation": self.observation.to_json(),
        })
    }
}

/// A finding as the check family's C3 object.
pub fn finding_json(finding: &Finding) -> Value {
    json!({
        "file": finding.file,
        "path": finding.path,
        "rule": finding.rule,
        "message": finding.message,
    })
}

/// The `--take` document, with the plugin errors that dropped the pack's look
/// when it failed (ui-plugin spec §10): the takes still pass, so the look's
/// failure is reported beside them rather than among them.
pub fn takes_json(runs: &[CaseRun], plugin: &[Finding]) -> Value {
    json!({
        "takes": runs.iter().map(CaseRun::to_json).collect::<Vec<_>>(),
        "plugin": plugin.iter().map(finding_json).collect::<Vec<_>>(),
    })
}

/// Print one case's text result.
pub fn print_case(run: &CaseRun) {
    if let Some(kept) = &run.kept {
        println!("kept: {}", kept.display());
    }
    match &run.result {
        Ok(()) => {
            println!("PASS {} ({})", run.case, run.observation.surface());
            print!("{}", indent(&run.observation.to_text()));
            if run.live {
                println!("  live: nondeterministic, not regression evidence");
            }
        }
        Err(finding) => {
            println!("FAIL {}", run.case);
            println!("  {} {}: {}", finding.rule, finding.path, finding.message);
            print!("  observed: {}", indent(&run.observation.to_text()));
        }
    }
}

/// Print one finding in the text form.
pub fn print_finding(finding: &Finding) {
    let path = match &finding.path {
        Location::File => String::new(),
        other => format!(" {other}"),
    };
    println!(
        "{}:{} {}: {}",
        finding.file, path, finding.rule, finding.message
    );
}

fn indent(text: &str) -> String {
    text.replace('\n', "\n  ")
}

/// Whether a format is JSON.
pub fn is_json(format: Format) -> bool {
    matches!(format, Format::Json)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keiko::finding::rules;

    /// The check's own output adds a severity (§8); Keiko's keeps the four C3
    /// fields it has always printed.
    #[test]
    fn a_keiko_finding_json_has_the_four_fields_and_no_severity() {
        let finding = Finding::new(
            "tests/a.keiko",
            Location::Line(2),
            rules::EXPECT,
            "expected 1",
        );
        assert_eq!(finding.severity, unmei_engine::Severity::Error);
        let value = finding_json(&finding);
        let object = value.as_object().expect("one JSON object");
        let mut keys: Vec<&str> = object.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(keys, ["file", "message", "path", "rule"]);
    }
}
