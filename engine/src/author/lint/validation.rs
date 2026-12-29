//! Each rule's own fields, judged before any line is read (authoring-profile
//! spec §3).
//!
//! An unknown `kind`, a field outside its kind, a `max` of 0 or none, an empty
//! `words` or `allowed`, a `punctuation` with no setting or a setting this build
//! does not know, a `pattern` without `regex` or `message`, with an empty one of
//! the two or with a `message` over its length, and a `scenes` entry that names
//! no scene in the pack are all `author.rule.invalid`; a `regex` the crate
//! refuses or one over §7's caps is `author.rule.invalid` and `author.cap`. The
//! rule is then refused rather than evaluated, so the lint reports nothing
//! beside a guess (spec §11 rule 10).

use crate::content::Pack;
use crate::finding::{rules, Finding, Location};

use super::super::caps;
use super::super::profile::Rule;
use super::pattern::{Pattern, Refusal, MAX_MESSAGE_CHARS, MAX_REGEX_BYTES, MAX_REGEX_CHARS};
use super::punctuation::{Dash, Ellipsis, Mark, Punctuation};
use super::Kind;

#[derive(Clone, Copy)]
pub(super) enum Scope<'a> {
    Source,
    Translation(&'a str),
}

impl Scope<'_> {
    fn path(self, index: usize, field: Option<&str>) -> String {
        let prefix = match self {
            Scope::Source => format!("rules[{index}]"),
            Scope::Translation(tag) => format!("translations.{tag}.rules[{index}]"),
        };
        match field {
            Some(field) => format!("{prefix}.{field}"),
            None => prefix,
        }
    }

    fn allows_speakers_kind(self) -> bool {
        matches!(self, Scope::Source)
    }

    fn kind_list(self) -> &'static str {
        match self {
            Scope::Source => {
                "it reads `max_length`, `banned`, `speakers`, `punctuation` and `pattern`"
            }
            Scope::Translation(_) => {
                "a translation rule reads `max_length`, `banned`, `punctuation` and `pattern`"
            }
        }
    }
}

/// Judge one rule's own fields, returning the kind ready to evaluate or the
/// findings that make the rule invalid. `pack` is `None` when the caller holds
/// no loaded pack, and then a `scenes` entry has no scene list to be judged
/// against.
pub(super) fn check(
    index: usize,
    rule: &Rule,
    pack: Option<&Pack>,
    file: &str,
    scope: Scope,
    findings: &mut Vec<Finding>,
) -> Option<Kind> {
    let Some(name) = KindName::parse(&rule.kind) else {
        invalid(
            scope,
            index,
            file,
            Some("kind"),
            format!(
                "`{}` is not a kind this build reads; {}",
                rule.kind,
                scope.kind_list()
            ),
            findings,
        );
        return None;
    };
    if name == KindName::Speakers && !scope.allows_speakers_kind() {
        invalid(
            scope,
            index,
            file,
            Some("kind"),
            "`speakers` is a rule kind a translation may not use; a translation rule uses `max_length`, `banned`, `punctuation` and `pattern`".to_string(),
            findings,
        );
        return None;
    }
    for (field, takes, set) in KIND_FIELDS {
        if set(rule) && *takes != name {
            invalid(
                scope,
                index,
                file,
                Some(field),
                format!("the field `{field}` is outside kind `{}`", rule.kind),
                findings,
            );
        }
    }
    let kind = match name {
        KindName::MaxLength => max_length_kind(scope, index, rule, file, findings)?,
        KindName::Banned => banned_kind(scope, index, rule, file, findings)?,
        KindName::Speakers => speakers_kind(scope, index, rule, file, findings)?,
        KindName::Punctuation => punctuation_kind(scope, index, rule, file, findings)?,
        KindName::Pattern => pattern_kind(scope, index, rule, file, findings)?,
    };
    check_scenes(scope, index, rule, pack, file, findings);
    Some(kind)
}

/// The kind a rule's `kind` names, which this build reads five of (spec §3).
#[derive(Clone, Copy, PartialEq, Eq)]
enum KindName {
    MaxLength,
    Banned,
    Speakers,
    Punctuation,
    Pattern,
}

impl KindName {
    fn parse(name: &str) -> Option<KindName> {
        match name {
            "max_length" => Some(KindName::MaxLength),
            "banned" => Some(KindName::Banned),
            "speakers" => Some(KindName::Speakers),
            "punctuation" => Some(KindName::Punctuation),
            "pattern" => Some(KindName::Pattern),
            _ => None,
        }
    }
}

/// Every field a rule may set: its name, the kind that takes it, and how the
/// profile records whether the rule set it. One table, so a kind's fields and the
/// rule's own `Option` fields cannot drift apart.
type Field = (&'static str, KindName, fn(&Rule) -> bool);

const KIND_FIELDS: &[Field] = &[
    ("max", KindName::MaxLength, |rule| rule.max.is_some()),
    ("words", KindName::Banned, |rule| rule.words.is_some()),
    ("case_sensitive", KindName::Banned, |rule| {
        rule.case_sensitive.is_some()
    }),
    ("whole_words", KindName::Banned, |rule| {
        rule.whole_words.is_some()
    }),
    ("allowed", KindName::Speakers, |rule| rule.allowed.is_some()),
    ("ellipsis", KindName::Punctuation, |rule| {
        rule.ellipsis.is_some()
    }),
    ("dash", KindName::Punctuation, |rule| rule.dash.is_some()),
    ("quotes", KindName::Punctuation, |rule| {
        rule.quotes.is_some()
    }),
    ("apostrophe", KindName::Punctuation, |rule| {
        rule.apostrophe.is_some()
    }),
    ("regex", KindName::Pattern, |rule| rule.regex.is_some()),
    ("message", KindName::Pattern, |rule| rule.message.is_some()),
];

fn max_length_kind(
    scope: Scope,
    index: usize,
    rule: &Rule,
    file: &str,
    findings: &mut Vec<Finding>,
) -> Option<Kind> {
    let max = match rule.max {
        Some(0) => {
            invalid(
                scope,
                index,
                file,
                Some("max"),
                "`max` is 0; a `max_length` rule takes at least 1".to_string(),
                findings,
            );
            return None;
        }
        None => {
            invalid(
                scope,
                index,
                file,
                Some("max"),
                "a `max_length` rule needs `max`".to_string(),
                findings,
            );
            return None;
        }
        Some(max) => max as usize,
    };
    Some(Kind::MaxLength { max })
}

fn banned_kind(
    scope: Scope,
    index: usize,
    rule: &Rule,
    file: &str,
    findings: &mut Vec<Finding>,
) -> Option<Kind> {
    let words = list(
        scope,
        index,
        rule.words.as_deref(),
        "banned",
        "words",
        file,
        findings,
    )?;
    Some(Kind::Banned {
        folded: words.iter().map(|word| word.to_lowercase()).collect(),
        words,
        case_sensitive: rule.case_sensitive.unwrap_or(false),
        whole_words: rule.whole_words.unwrap_or(true),
    })
}

fn speakers_kind(
    scope: Scope,
    index: usize,
    rule: &Rule,
    file: &str,
    findings: &mut Vec<Finding>,
) -> Option<Kind> {
    Some(Kind::Speakers {
        allowed: list(
            scope,
            index,
            rule.allowed.as_deref(),
            "speakers",
            "allowed",
            file,
            findings,
        )?,
    })
}

fn punctuation_kind(
    scope: Scope,
    index: usize,
    rule: &Rule,
    file: &str,
    findings: &mut Vec<Finding>,
) -> Option<Kind> {
    let ellipsis = form(
        scope,
        index,
        rule.ellipsis.as_deref(),
        ELLIPSIS_FORMS,
        "ellipsis",
        file,
        findings,
    )?;
    let dash = form(
        scope,
        index,
        rule.dash.as_deref(),
        DASH_SETTINGS,
        "dash",
        file,
        findings,
    )?;
    let quotes = form(
        scope,
        index,
        rule.quotes.as_deref(),
        MARK_SETTINGS,
        "quotes",
        file,
        findings,
    )?;
    let apostrophe = form(
        scope,
        index,
        rule.apostrophe.as_deref(),
        MARK_SETTINGS,
        "apostrophe",
        file,
        findings,
    )?;
    if ellipsis.is_none() && dash.is_none() && quotes.is_none() && apostrophe.is_none() {
        invalid(
            scope,
            index,
            file,
            None,
            "a `punctuation` rule sets none of `ellipsis`, `dash`, `quotes` or `apostrophe`"
                .to_string(),
            findings,
        );
        return None;
    }
    Some(Kind::Punctuation(Punctuation {
        ellipsis,
        dash,
        quotes,
        apostrophe,
    }))
}

/// A `pattern` rule: both fields are required and each holds text, the `message`
/// is at most §3's length, and the `regex` passes §7's two caps before it is
/// compiled (spec §3, §7).
fn pattern_kind(
    scope: Scope,
    index: usize,
    rule: &Rule,
    file: &str,
    findings: &mut Vec<Finding>,
) -> Option<Kind> {
    let (regex, message) = match (rule.regex.as_deref(), rule.message.as_deref()) {
        (Some(regex), Some(message)) => (regex, message),
        (regex, message) => {
            for (field, set) in [("regex", regex.is_some()), ("message", message.is_some())] {
                if !set {
                    invalid(
                        scope,
                        index,
                        file,
                        Some(field),
                        format!("a `pattern` rule needs `{field}`"),
                        findings,
                    );
                }
            }
            return None;
        }
    };
    match Pattern::new(regex, message) {
        Ok(pattern) => Some(Kind::Pattern(pattern)),
        Err(Refusal::EmptyRegex) => {
            invalid(
                scope,
                index,
                file,
                Some("regex"),
                "the `regex` is empty, so it would match every line".to_string(),
                findings,
            );
            None
        }
        Err(Refusal::EmptyMessage) => {
            invalid(
                scope,
                index,
                file,
                Some("message"),
                "the `message` is blank; it is what a break reports".to_string(),
                findings,
            );
            None
        }
        Err(Refusal::MessageTooLong { found }) => {
            invalid(
                scope,
                index,
                file,
                Some("message"),
                format!(
                    "the message holds {found} characters; a `pattern` message holds at most {MAX_MESSAGE_CHARS}"
                ),
                findings,
            );
            None
        }
        Err(Refusal::TooManyChars { found }) => {
            findings.push(caps::cap(
                file,
                scope.path(index, Some("regex")),
                format!("the regex holds {found} characters; the cap is {MAX_REGEX_CHARS}"),
            ));
            None
        }
        Err(Refusal::OverSizeCap) => {
            findings.push(caps::cap(
                file,
                scope.path(index, Some("regex")),
                format!(
                    "the regex's compiled program exceeds the cap of {MAX_REGEX_BYTES} bytes; the `regex` crate reports the cap, not the size reached"
                ),
            ));
            None
        }
        Err(Refusal::Syntax(reason)) => {
            invalid(
                scope,
                index,
                file,
                Some("regex"),
                format!("the regex does not compile: {reason}"),
                findings,
            );
            None
        }
    }
}

/// A `words` or `allowed` list, which spec §3 rejects empty and the profile may
/// leave out altogether.
fn list(
    scope: Scope,
    index: usize,
    entries: Option<&[String]>,
    kind: &str,
    field: &str,
    file: &str,
    findings: &mut Vec<Finding>,
) -> Option<Vec<String>> {
    let Some(entries) = entries.filter(|entries| !entries.is_empty()) else {
        invalid(
            scope,
            index,
            file,
            Some(field),
            format!("a `{kind}` rule needs at least one entry in `{field}`"),
            findings,
        );
        return None;
    };
    Some(entries.to_vec())
}

/// One settings table: a `punctuation` setting's authored value and the form it
/// names.
type Forms<T> = &'static [(&'static str, T)];

const ELLIPSIS_FORMS: Forms<Ellipsis> = &[
    ("three_dots", Ellipsis::ThreeDots),
    ("character", Ellipsis::Character),
];

const DASH_SETTINGS: Forms<Dash> = &[
    ("em", Dash::Em),
    ("spaced_en", Dash::SpacedEn),
    ("double_hyphen", Dash::DoubleHyphen),
];

const MARK_SETTINGS: Forms<Mark> = &[("straight", Mark::Straight), ("curly", Mark::Curly)];

/// One `punctuation` setting's form, or the finding that its value names no form
/// this build reads. `None` is the setting the profile leaves out.
fn form<T: Copy>(
    scope: Scope,
    index: usize,
    value: Option<&str>,
    forms: Forms<T>,
    setting: &str,
    file: &str,
    findings: &mut Vec<Finding>,
) -> Option<Option<T>> {
    let Some(value) = value else {
        return Some(None);
    };
    let Some((_, form)) = forms.iter().find(|(name, _)| *name == value) else {
        let names: Vec<String> = forms.iter().map(|(name, _)| format!("`{name}`")).collect();
        invalid(
            scope,
            index,
            file,
            Some(setting),
            format!(
                "`{setting}` is `{value}`; it is one of {}",
                names.join(", ")
            ),
            findings,
        );
        return None;
    };
    Some(Some(*form))
}

/// A `scenes` entry that names no scene in the pack is invalid; a `speakers` key
/// that matches no speaker is no finding (spec §3).
fn check_scenes(
    scope: Scope,
    index: usize,
    rule: &Rule,
    pack: Option<&Pack>,
    file: &str,
    findings: &mut Vec<Finding>,
) {
    let Some(pack) = pack else {
        return;
    };
    for scene in &rule.scenes {
        if !pack.scenes.contains_key(scene) {
            invalid(
                scope,
                index,
                file,
                Some("scenes"),
                format!("`{scene}` is not a scene in this pack"),
                findings,
            );
        }
    }
}

/// An `author.rule.invalid` finding: the rule it names, and the field when the
/// rule has one.
fn invalid(
    scope: Scope,
    index: usize,
    file: &str,
    field: Option<&str>,
    message: String,
    findings: &mut Vec<Finding>,
) {
    findings.push(Finding::new(
        file,
        Location::Field(scope.path(index, field)),
        rules::AUTHOR_RULE_INVALID,
        message,
    ));
}
