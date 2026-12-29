//! The hand-walked RON values every plugin file shares, the UI plugin's and the
//! stage plugin's alike: a field map that reports unknown and missing
//! properties where the author wrote them, the scalar readers the token, node,
//! track and look parsers build on, and the `{group.name}` reference form.
//!
//! The plugin files are walked by hand rather than derived, because a finding
//! must carry the field path and an unknown property must never be dropped
//! silently (slice-1 design note, "RON syntax"). This module owns the walking,
//! not the vocabulary: the token and node modules name what each field means.

use std::collections::BTreeMap;

use crate::finding::{rules, Finding, Location};

/// Where one plugin file's parser reports, and the findings it adds: the
/// format's `parse` rule for a malformed field and its `cap` rule for a file
/// over one.
pub(crate) struct Report<'a> {
    file: &'a str,
    findings: &'a mut Vec<Finding>,
    parse: &'static str,
    cap: &'static str,
}

impl<'a> Report<'a> {
    pub(crate) fn new(
        file: &'a str,
        findings: &'a mut Vec<Finding>,
        parse: &'static str,
        cap: &'static str,
    ) -> Self {
        Report {
            file,
            findings,
            parse,
            cap,
        }
    }

    /// A `parse` finding at a field path. A file's root has no path, so an
    /// empty one is the file itself.
    pub(crate) fn claim(&mut self, path: &str, message: impl Into<String>) {
        self.rule(path, self.parse, message);
    }

    pub(crate) fn rule(&mut self, path: &str, rule: &str, message: impl Into<String>) {
        let location = if path.is_empty() {
            Location::File
        } else {
            Location::Field(path.to_string())
        };
        self.findings
            .push(Finding::new(self.file, location, rule, message));
    }

    /// How many findings the parser has added so far: a pass that reports
    /// beside nothing reads the count before and after its entries.
    pub(crate) fn len(&self) -> usize {
        self.findings.len()
    }

    /// A `cap` finding, which is about the file rather than one field.
    pub(crate) fn cap(&mut self, message: impl Into<String>) {
        self.findings
            .push(Finding::new(self.file, Location::File, self.cap, message));
    }

    /// A warning at a field path: a real finding that keeps the plugin loaded, so
    /// a style written ahead of its scenes never changes a player's look (sounds
    /// and speaker style spec §10).
    pub(crate) fn warn(&mut self, path: &str, rule: &str, message: impl Into<String>) {
        let location = if path.is_empty() {
            Location::File
        } else {
            Location::Field(path.to_string())
        };
        self.findings
            .push(Finding::warning(self.file, location, rule, message));
    }

    /// A reference that is written as one but names no token the group holds.
    pub(crate) fn unknown_token(&mut self, path: &str, reference: &str, expected: &str) {
        self.rule(
            path,
            rules::UI_TOKEN_UNKNOWN,
            format!("`{reference}` is not a {expected} token"),
        );
    }

    /// A reference chain that returns to a token it is already resolving.
    pub(crate) fn cycle(&mut self, path: &str, chain: &str) {
        self.rule(
            path,
            rules::UI_TOKEN_CYCLE,
            format!("the token reference cycle runs {chain}"),
        );
    }
}

/// One RON struct or map, split into named fields. Known fields are taken as
/// their parser reads them, so whatever is left over is a property the format
/// does not have there.
pub(crate) struct Fields {
    path: String,
    entries: BTreeMap<String, ron::Value>,
}

impl Fields {
    pub(crate) fn new(value: ron::Value, path: &str, report: &mut Report) -> Option<Fields> {
        let entries = match named_fields(value) {
            Ok(entries) => entries,
            Err(FieldError::NotAMap(kind)) => {
                report.claim(path, format!("expected a map, found {kind}"));
                return None;
            }
            Err(FieldError::KeyNotString(kind)) => {
                report.claim(path, format!("a field name must be a string, found {kind}"));
                return None;
            }
        };
        Some(Fields {
            path: path.to_string(),
            entries,
        })
    }

    /// The path of one field, such as `root.padding.top`.
    pub(crate) fn path(&self, name: &str) -> String {
        if self.path.is_empty() {
            name.to_string()
        } else {
            format!("{}.{}", self.path, name)
        }
    }

    pub(crate) fn take(&mut self, name: &str) -> Option<ron::Value> {
        self.entries.remove(name)
    }

    pub(crate) fn has(&self, name: &str) -> bool {
        self.entries.contains_key(name)
    }

    /// Report every field nobody took as an unknown property. `context` names
    /// the shape (`on a \`text\` node`, `in a colour`) so the message says why
    /// the property is not there.
    pub(crate) fn finish(&mut self, report: &mut Report, context: &str) -> bool {
        let mut clear = true;
        for name in self.entries.keys() {
            report.claim(
                &self.path(name),
                format!("unknown property `{name}`{context}"),
            );
            clear = false;
        }
        clear
    }
}

/// A required field that was not written.
pub(crate) fn require(
    value: Option<ron::Value>,
    path: String,
    name: &str,
    report: &mut Report,
) -> Option<ron::Value> {
    match value {
        Some(value) => Some(value),
        None => {
            report.claim(&path, format!("missing `{name}`"));
            None
        }
    }
}

pub(crate) fn string(value: ron::Value, path: &str, report: &mut Report) -> Option<String> {
    match value {
        ron::Value::String(text) => Some(text),
        other => {
            report.claim(
                path,
                format!("expected a string, found {}", kind_name(&other)),
            );
            None
        }
    }
}

/// A finite number, authored as an integer or a float.
pub(crate) fn number(value: ron::Value, path: &str, report: &mut Report) -> Option<f64> {
    match value {
        ron::Value::Number(number) => {
            let number = number.into_f64();
            if number.is_finite() {
                Some(number)
            } else {
                report.claim(path, format!("expected a finite number, found {number}"));
                None
            }
        }
        other => {
            report.claim(
                path,
                format!("expected a number, found {}", kind_name(&other)),
            );
            None
        }
    }
}

/// A number that must be whole, such as a weight or a z-index, within the
/// range its field stores.
pub(crate) fn whole(
    value: ron::Value,
    path: &str,
    min: f64,
    max: f64,
    report: &mut Report,
) -> Option<i64> {
    let number = number(value, path, report)?;
    if number.fract() != 0.0 || number < min || number > max {
        report.claim(
            path,
            format!("expected a whole number from {min} to {max}, found {number}"),
        );
        return None;
    }
    Some(number as i64)
}

pub(crate) fn seq(value: ron::Value, path: &str, report: &mut Report) -> Option<Vec<ron::Value>> {
    match value {
        ron::Value::Seq(items) => Some(items),
        other => {
            report.claim(
                path,
                format!("expected a list, found {}", kind_name(&other)),
            );
            None
        }
    }
}

/// One of the format's lowercase kebab-case names: `"column"`, `"cover"`,
/// `"ease-in-out"`. The message lists every name the field does take.
pub(crate) fn variant<T: Copy>(
    value: ron::Value,
    path: &str,
    options: &[(&str, T)],
    report: &mut Report,
) -> Option<T> {
    let name = string(value, path, report)?;
    if let Some((_, variant)) = options.iter().find(|(option, _)| *option == name) {
        return Some(*variant);
    }
    let names = options
        .iter()
        .map(|(option, _)| format!("`{option}`"))
        .collect::<Vec<_>>()
        .join(", ");
    report.claim(path, format!("`{name}` is not one of {names}"));
    None
}

/// The `group.name` inside `{group.name}`. `None` for text that is not a
/// reference, which the caller reports as the wrong type for the field.
pub(crate) fn reference(text: &str) -> Option<(&str, &str)> {
    let inner = text.strip_prefix('{')?.strip_suffix('}')?;
    let (group, name) = inner.split_once('.')?;
    if group.is_empty() || name.is_empty() {
        return None;
    }
    Some((group, name))
}

/// Whether the author wrote a reference at all. A malformed one or one naming
/// no token is an unknown token, never a silently accepted string.
pub(crate) fn is_reference(text: &str) -> bool {
    text.starts_with('{')
}

/// Why a parsed struct or map could not be split into its named fields: it is
/// not one, or a field name is not a string. Both carry what the value is.
pub(crate) enum FieldError {
    NotAMap(&'static str),
    KeyNotString(&'static str),
}

/// One RON struct or map split into its named fields, or the reason it is not
/// one. RON reads `()` as the unit value, not an empty struct, and it is how an
/// author writes a value with no fields; every other non-map is the wrong shape.
pub(crate) fn named_fields(value: ron::Value) -> Result<BTreeMap<String, ron::Value>, FieldError> {
    let ron::Value::Map(map) = value else {
        return match value {
            ron::Value::Unit => Ok(BTreeMap::new()),
            other => Err(FieldError::NotAMap(kind_name(&other))),
        };
    };
    let mut entries = BTreeMap::new();
    for (key, value) in map {
        match key {
            ron::Value::String(name) => {
                entries.insert(name, value);
            }
            other => return Err(FieldError::KeyNotString(kind_name(&other))),
        }
    }
    Ok(entries)
}

pub(crate) fn kind_name(value: &ron::Value) -> &'static str {
    match value {
        ron::Value::Bool(_) => "a bool",
        ron::Value::Char(_) => "a character",
        ron::Value::Map(_) => "a map",
        ron::Value::Number(_) => "a number",
        ron::Value::Option(_) => "an option",
        ron::Value::String(_) => "a string",
        ron::Value::Bytes(_) => "bytes",
        ron::Value::Seq(_) => "a list",
        ron::Value::Unit => "an empty value",
    }
}
