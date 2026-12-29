//! Reading one plugin file for the hand-walked passes: its bytes, its UTF-8
//! text and its RON value.
//!
//! Every plugin file that is read as RON or as prose — a manifest, a token
//! table and a surface tree in one format, a profile and its style guide in
//! another — comes through here, so a read or syntax failure reads the same
//! whichever file it came from. Both are file-level findings of the folder's
//! own, never a field path.

use crate::finding::Finding;

use super::{Folder, Source};

/// RON's own guard against a stack overflow from a deeply nested document. Its
/// default, 128, is below what a format's depth cap may need, so a tree one node
/// too deep would read as invalid RON instead of the cap finding the spec names.
/// 256 parses well past every cap and still bounds an untrusted file; anything
/// deeper is a parse finding for exceeding it.
const RECURSION_LIMIT: usize = 256;

pub(super) fn read_ron(
    folder: &Folder,
    source: &dyn Source,
    path: &str,
    what: &str,
    findings: &mut Vec<Finding>,
) -> Option<ron::Value> {
    let file = source.display(path);
    let text = read_text(folder, source, path, what, findings)?;
    let options = ron::Options::default().with_recursion_limit(RECURSION_LIMIT);
    match options.from_str(&text) {
        Ok(value) => Some(value),
        Err(error) => {
            findings.push(folder.parse_finding(file, format!("invalid RON: {error}")));
            None
        }
    }
}

/// The `format_version` field of a plugin file, read from the value the file
/// parsed to before the rest of its shape is judged, so a version this build
/// does not read reports its version rather than its fields.
pub(super) fn format_version(value: &ron::Value) -> Result<u32, String> {
    let ron::Value::Map(fields) = value else {
        return Err("expected a structure with fields".to_string());
    };
    let field = fields.iter().find_map(|(key, value)| match key {
        ron::Value::String(name) if name == "format_version" => Some(value),
        _ => None,
    });
    let Some(ron::Value::Number(number)) = field else {
        return Err(match field {
            None => "missing field `format_version`".to_string(),
            Some(_) => "format_version is not a number".to_string(),
        });
    };
    let number = number.into_f64();
    if number.fract() != 0.0 || !(0.0..=f64::from(u32::MAX)).contains(&number) {
        return Err(format!(
            "format_version is not a whole number, found {number}"
        ));
    }
    Ok(number as u32)
}

pub(super) fn read_text(
    folder: &Folder,
    source: &dyn Source,
    path: &str,
    what: &str,
    findings: &mut Vec<Finding>,
) -> Option<String> {
    let file = source.display(path);
    let bytes = match source.read(path) {
        Ok(bytes) => bytes,
        Err(reason) => {
            findings.push(folder.read_finding(file, format!("cannot read the {what}: {reason}")));
            return None;
        }
    };
    match String::from_utf8(bytes) {
        Ok(text) => Some(text),
        Err(_) => {
            findings.push(folder.parse_finding(file, format!("the {what} is not UTF-8")));
            None
        }
    }
}
