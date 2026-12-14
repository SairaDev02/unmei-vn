//! Helpers the engine's integration tests share (docs/testing.md).
//!
//! Each test binary compiles this module for itself, so it holds only what more
//! than one of them reads.

use unmei_engine::Finding;

/// A finding as `(file, path, rule)`, the shape the engine's tests compare.
pub fn reported(findings: &[Finding]) -> Vec<(&str, String, &str)> {
    findings
        .iter()
        .map(|finding| {
            (
                finding.file.as_str(),
                finding.path.to_string(),
                finding.rule.as_str(),
            )
        })
        .collect()
}
