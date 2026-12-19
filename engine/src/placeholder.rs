//! `{name}` placeholder scanning shared by interface copy, say-line
//! interpolation, Backlog capture and language-pack validation.

use std::collections::BTreeSet;

/// One piece of a template: literal text, a well-delimited `{name}` reference,
/// or the unterminated suffix that starts at a `{` with no closing `}`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Segment<'a> {
    /// Text outside any `{name}` reference.
    Literal(&'a str),
    /// The name between a `{` and the next `}`.
    Reference(&'a str),
    /// A `{` with no closing `}` anywhere after it, with the text from it on.
    Unterminated(&'a str),
}

/// Split `text` into literal text, `{name}` references and an unterminated
/// suffix. A `{` runs to the next `}`, so a brace inside a name stays in it.
pub fn segments(text: &str) -> Vec<Segment<'_>> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        if open > 0 {
            found.push(Segment::Literal(&rest[..open]));
        }
        let after = &rest[open + 1..];
        match after.find('}') {
            Some(close) => {
                found.push(Segment::Reference(&after[..close]));
                rest = &after[close + 1..];
            }
            None => {
                found.push(Segment::Unterminated(&rest[open..]));
                return found;
            }
        }
    }
    if !rest.is_empty() {
        found.push(Segment::Literal(rest));
    }
    found
}

/// The distinct well-formed `{name}` references `text` carries, or the reason
/// one is malformed.
pub fn placeholders(text: &str) -> Result<BTreeSet<String>, String> {
    let mut names = BTreeSet::new();
    for segment in segments(text) {
        match segment {
            Segment::Literal(_) => {}
            Segment::Unterminated(_) => {
                return Err("unterminated `{` in text (missing `}`)".to_string());
            }
            Segment::Reference(name) => {
                if name.is_empty() {
                    return Err("empty `{}` variable reference".to_string());
                }
                if !name.chars().all(|character| {
                    character.is_ascii_lowercase() || character.is_ascii_digit() || character == '_'
                }) {
                    return Err(format!(
                        "variable reference `{{{name}}}` is not a valid name"
                    ));
                }
                names.insert(name.to_string());
            }
        }
    }
    Ok(names)
}

/// How `text`'s placeholder set differs from `expected`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Changes {
    /// Expected names the text drops, in name order.
    pub missing: Vec<String>,
    /// Names the text carries that `expected` does not declare, in name order.
    pub extra: Vec<String>,
}

/// Compare `text`'s placeholder set with `expected`, returning the malformed
/// placeholder reason when the text has one.
pub fn compare<'a>(
    text: &str,
    expected: impl IntoIterator<Item = &'a str>,
) -> Result<Changes, String> {
    let found = placeholders(text)?;
    let expected: BTreeSet<String> = expected.into_iter().map(str::to_string).collect();
    Ok(Changes {
        missing: expected.difference(&found).cloned().collect(),
        extra: found.difference(&expected).cloned().collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segments_keep_literals_references_and_an_unterminated_suffix() {
        assert_eq!(
            segments("Hello {name}, meet {other}."),
            [
                Segment::Literal("Hello "),
                Segment::Reference("name"),
                Segment::Literal(", meet "),
                Segment::Reference("other"),
                Segment::Literal("."),
            ]
        );
        assert_eq!(
            segments("A { that no brace closes"),
            [
                Segment::Literal("A "),
                Segment::Unterminated("{ that no brace closes"),
            ]
        );
        assert_eq!(segments(""), []);
    }

    #[test]
    fn placeholders_read_each_well_formed_reference() {
        assert_eq!(
            placeholders("Hello {name}, meet {other} and {name}.").unwrap(),
            BTreeSet::from(["name".to_string(), "other".to_string()])
        );
        assert_eq!(placeholders("no placeholders").unwrap(), BTreeSet::new());
    }

    #[test]
    fn malformed_references_are_errors() {
        for text in ["{unclosed", "{}", "{Bad}", "{bad-name}", "ok {x} {y"] {
            assert!(placeholders(text).is_err(), "{text}");
        }
    }

    #[test]
    fn compare_reports_missing_and_extra_names_and_malformed_text() {
        let expected = ["name", "count"];
        assert_eq!(
            compare("{count} for {name}", expected),
            Ok(Changes {
                missing: Vec::new(),
                extra: Vec::new(),
            })
        );
        assert_eq!(
            compare("{count} {other}", expected),
            Ok(Changes {
                missing: vec!["name".to_string()],
                extra: vec!["other".to_string()],
            })
        );
        assert!(compare("{broken", expected).is_err());
    }
}
