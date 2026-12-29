//! Copy overrides against the copy table (spec §5): a key the table holds, a
//! value within the format's cap and one that keeps the key's placeholders.
//!
//! A UI plugin's manifest and a language pack's `lang.ron` carry the same map
//! under their own rule ids, so the judgement is one pass. A value may move a
//! placeholder within its sentence; what it may not do is drop one the key
//! declares or name one the key does not, because the engine fills a key's
//! declared placeholders and the rest would reach the screen.

use std::collections::{BTreeMap, BTreeSet};

use crate::finding::{Finding, Location};
use crate::placeholder::{placeholders, segments, Segment};

use super::key;

/// What one format reports a copy override's problems under, the most
/// characters one override may hold, and whether a placeholder `{` no `}` closes
/// is a finding rather than text.
pub(crate) struct OverrideRules {
    pub unknown: &'static str,
    pub cap: &'static str,
    pub placeholder: &'static str,
    pub max_chars: usize,
    pub strict: bool,
}

/// Judge every override in `copy` against the copy table, reporting at `file`
/// under the format's own rule ids.
pub(crate) fn check_overrides(
    file: &str,
    copy: &BTreeMap<String, String>,
    rules: &OverrideRules,
    findings: &mut Vec<Finding>,
) {
    for (id, text) in copy {
        let path = format!("copy[\"{id}\"]");
        let Some(key) = key(id) else {
            push(
                file,
                &path,
                rules.unknown,
                format!("the copy table has no key `{id}`"),
                findings,
            );
            continue;
        };
        let length = text.chars().count();
        if length > rules.max_chars {
            push(
                file,
                &path,
                rules.cap,
                format!(
                    "the override of `{id}` is {length} characters; the cap is {}",
                    rules.max_chars
                ),
                findings,
            );
        }
        if rules.strict {
            if let Err(reason) = placeholders(text) {
                push(
                    file,
                    &path,
                    rules.placeholder,
                    format!("the override of `{id}` has a malformed placeholder: {reason}"),
                    findings,
                );
                continue;
            }
        }
        let found: BTreeSet<&str> = references(text).into_iter().collect();
        for declared in key.placeholders.iter().collect::<BTreeSet<_>>() {
            if !found.contains(declared) {
                push(
                    file,
                    &path,
                    rules.placeholder,
                    format!("the override of `{id}` drops the placeholder `{{{declared}}}`"),
                    findings,
                );
            }
        }
        for name in &found {
            if !key.placeholders.contains(name) {
                push(
                    file,
                    &path,
                    rules.placeholder,
                    format!(
                        "the override of `{id}` names the placeholder `{{{name}}}`, which the key does not declare"
                    ),
                    findings,
                );
            }
        }
    }
}

/// Every `{name}` `text` carries, in the order it carries them, with a brace no
/// `}` closes read as text.
pub(crate) fn references(text: &str) -> Vec<&str> {
    segments(text)
        .into_iter()
        .filter_map(|segment| match segment {
            Segment::Reference(name) => Some(name),
            _ => None,
        })
        .collect()
}

fn push(file: &str, path: &str, rule: &str, message: String, findings: &mut Vec<Finding>) {
    findings.push(Finding::new(
        file,
        Location::Field(path.to_string()),
        rule,
        message,
    ));
}
