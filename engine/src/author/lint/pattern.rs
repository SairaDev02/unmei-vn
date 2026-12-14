//! The `pattern` kind: one regular expression, compiled once and matched anywhere
//! in a say-line's text, with the message a break reports (authoring-profile spec
//! §3, §7).
//!
//! The crate that compiles it matches in time linear in the text, so no pattern
//! an author writes can hang the check (§3's Regex paragraph, §11 rule 9). §7
//! caps one `regex` twice — by the characters authored and by the size its
//! compiled program may reach — and the builder enforces the second, so an
//! over-limit pattern is refused rather than compiled large. §3 caps the
//! `message`.

use regex::{Error, Regex, RegexBuilder};

/// The characters one authored `regex` may hold (spec §7).
pub const MAX_REGEX_CHARS: usize = 256;

/// The bytes one `regex`'s compiled program may reach (spec §7).
pub const MAX_REGEX_BYTES: usize = 1024 * 1024;

/// The characters a `pattern`'s `message` may hold (spec §3).
pub const MAX_MESSAGE_CHARS: usize = 200;

/// One `pattern` rule ready to judge a line: the expression it may not match and
/// the message a break carries (spec §3).
#[derive(Clone, Debug)]
pub(super) struct Pattern {
    regex: Regex,
    message: String,
}

impl PartialEq for Pattern {
    fn eq(&self, other: &Pattern) -> bool {
        self.regex.as_str() == other.regex.as_str() && self.message == other.message
    }
}

impl Pattern {
    /// Judge one rule's `regex` and `message`, or the refusal that keeps the rule
    /// out of the lint. The rule's own shape is judged here rather than by its
    /// caller: an empty `regex` matches every line, and a blank `message` would
    /// report a finding that says nothing (spec §3, §7).
    pub(super) fn new(regex: &str, message: &str) -> Result<Pattern, Refusal> {
        if regex.is_empty() {
            return Err(Refusal::EmptyRegex);
        }
        let held = message.chars().count();
        if message.trim().is_empty() {
            return Err(Refusal::EmptyMessage);
        }
        if held > MAX_MESSAGE_CHARS {
            return Err(Refusal::MessageTooLong { found: held });
        }
        let found = regex.chars().count();
        if found > MAX_REGEX_CHARS {
            return Err(Refusal::TooManyChars { found });
        }
        let regex = RegexBuilder::new(regex)
            .size_limit(MAX_REGEX_BYTES)
            .build()
            .map_err(|error| match error {
                Error::CompiledTooBig(_) => Refusal::OverSizeCap,
                other => Refusal::Syntax(reason(&other)),
            })?;
        Ok(Pattern {
            regex,
            message: message.to_string(),
        })
    }

    /// The message a break carries, when the expression matches anywhere in the
    /// text (spec §3).
    pub(super) fn breaks(&self, text: &str) -> Option<String> {
        self.regex.is_match(text).then(|| self.message.clone())
    }

    /// The same rule as a prompt states it (spec §5): the expression, and the
    /// message the author wrote as the rule's instruction.
    pub(super) fn instruction(&self) -> String {
        format!(
            "Never write a line matching the pattern `{}`: {}",
            self.regex.as_str(),
            self.message
        )
    }
}

/// What keeps a `pattern` out of the lint: the shape of its own fields and
/// §7's two caps on its `regex`, apart from the syntax failure the crate reports
/// in its own kind.
pub(super) enum Refusal {
    /// The authored expression is empty, so it would match every line.
    EmptyRegex,
    /// The authored message holds no text, so a break would report a blank.
    EmptyMessage,
    /// The authored message is over §3's length cap.
    MessageTooLong { found: usize },
    /// The authored expression is over §7's character cap.
    TooManyChars { found: usize },
    /// The compiled program would pass §7's size cap.
    OverSizeCap,
    /// The crate refused the expression.
    Syntax(String),
}

/// The crate's own words for a refused expression. It prints them as a diagram
/// ending in one `error: …` line, and the finding carries that line alone so its
/// message stays one line.
fn reason(error: &Error) -> String {
    let text = error.to_string();
    let last = text
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .map(str::trim)
        .unwrap_or_else(|| text.trim());
    last.strip_prefix("error: ").unwrap_or(last).to_string()
}
