//! Each rule's own fields, judged before any line is read (authoring-profile
//! spec §3).
//!
//! An unknown `kind`, a field outside its kind, a `max` of 0 or none, an empty
//! `words` or `allowed`, a `punctuation` with no setting or a setting this build
//! does not know, and a `scenes` entry that names no scene in the pack are all
//! `author.rule.invalid`. The rule is then refused rather than evaluated, so the
//! lint reports nothing beside a guess (spec §11 rule 10).

use crate::content::Pack;
use crate::finding::{rules, Finding, Location};

use super::super::profile::Rule;
use super::punctuation::{Dash, Ellipsis, Mark, Punctuation};
use super::Kind;

/// Judge one rule's own fields, returning the kind ready to evaluate or the
/// findings that make the rule invalid.
pub(super) fn check(
    index: usize,
    rule: &Rule,
    pack: &Pack,
    file: &str,
    findings: &mut Vec<Finding>,
) -> Option<Kind> {
    let Some(name) = KindName::parse(&rule.kind) else {
        invalid(
            index,
            file,
            Some("kind"),
            format!(
                "`{}` is not a kind this build reads; it reads `max_length`, `banned`, `speakers` and `punctuation`",
                rule.kind
            ),
            findings,
        );
        return None;
    };
    for (field, set) in set_fields(rule) {
        if set && !name.fields().contains(&field) {
            invalid(
                index,
                file,
                Some(field),
                format!("the field `{field}` is outside kind `{}`", rule.kind),
                findings,
            );
        }
    }
    let kind = match name {
        KindName::MaxLength => max_length_kind(index, rule, file, findings)?,
        KindName::Banned => banned_kind(index, rule, file, findings)?,
        KindName::Speakers => speakers_kind(index, rule, file, findings)?,
        KindName::Punctuation => punctuation_kind(index, rule, file, findings)?,
    };
    check_scenes(index, rule, pack, file, findings);
    Some(kind)
}

/// The kind a rule's `kind` names, which this build reads four of (spec §3).
#[derive(Clone, Copy, PartialEq, Eq)]
enum KindName {
    MaxLength,
    Banned,
    Speakers,
    Punctuation,
}

impl KindName {
    fn parse(name: &str) -> Option<KindName> {
        match name {
            "max_length" => Some(KindName::MaxLength),
            "banned" => Some(KindName::Banned),
            "speakers" => Some(KindName::Speakers),
            "punctuation" => Some(KindName::Punctuation),
            _ => None,
        }
    }

    /// The fields this kind takes; a field outside them is an invalid rule.
    fn fields(self) -> &'static [&'static str] {
        match self {
            KindName::MaxLength => &["max"],
            KindName::Banned => &["words", "case_sensitive", "whole_words"],
            KindName::Speakers => &["allowed"],
            KindName::Punctuation => &["ellipsis", "dash", "quotes", "apostrophe"],
        }
    }
}

/// A rule's kind fields, with whether the profile set each of them. The type
/// keeps an absent field apart from one that holds its default.
fn set_fields(rule: &Rule) -> [(&'static str, bool); 11] {
    [
        ("max", rule.max.is_some()),
        ("words", rule.words.is_some()),
        ("case_sensitive", rule.case_sensitive.is_some()),
        ("whole_words", rule.whole_words.is_some()),
        ("allowed", rule.allowed.is_some()),
        ("ellipsis", rule.ellipsis.is_some()),
        ("dash", rule.dash.is_some()),
        ("quotes", rule.quotes.is_some()),
        ("apostrophe", rule.apostrophe.is_some()),
        ("regex", rule.regex.is_some()),
        ("message", rule.message.is_some()),
    ]
}

fn max_length_kind(
    index: usize,
    rule: &Rule,
    file: &str,
    findings: &mut Vec<Finding>,
) -> Option<Kind> {
    let max = match rule.max {
        Some(0) => {
            invalid(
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

fn banned_kind(index: usize, rule: &Rule, file: &str, findings: &mut Vec<Finding>) -> Option<Kind> {
    Some(Kind::Banned {
        words: list(
            index,
            rule.words.as_deref(),
            "banned",
            "words",
            file,
            findings,
        )?,
        case_sensitive: rule.case_sensitive.unwrap_or(false),
        whole_words: rule.whole_words.unwrap_or(true),
    })
}

fn speakers_kind(
    index: usize,
    rule: &Rule,
    file: &str,
    findings: &mut Vec<Finding>,
) -> Option<Kind> {
    Some(Kind::Speakers {
        allowed: list(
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
    index: usize,
    rule: &Rule,
    file: &str,
    findings: &mut Vec<Finding>,
) -> Option<Kind> {
    let ellipsis = form(
        index,
        rule.ellipsis.as_deref(),
        ELLIPSIS_FORMS,
        "ellipsis",
        file,
        findings,
    )?;
    let dash = form(
        index,
        rule.dash.as_deref(),
        DASH_SETTINGS,
        "dash",
        file,
        findings,
    )?;
    let quotes = form(
        index,
        rule.quotes.as_deref(),
        MARK_SETTINGS,
        "quotes",
        file,
        findings,
    )?;
    let apostrophe = form(
        index,
        rule.apostrophe.as_deref(),
        MARK_SETTINGS,
        "apostrophe",
        file,
        findings,
    )?;
    if ellipsis.is_none() && dash.is_none() && quotes.is_none() && apostrophe.is_none() {
        invalid(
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

/// A `words` or `allowed` list, which spec §3 rejects empty and the profile may
/// leave out altogether.
fn list(
    index: usize,
    entries: Option<&[String]>,
    kind: &str,
    field: &str,
    file: &str,
    findings: &mut Vec<Finding>,
) -> Option<Vec<String>> {
    let Some(entries) = entries.filter(|entries| !entries.is_empty()) else {
        invalid(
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
fn check_scenes(index: usize, rule: &Rule, pack: &Pack, file: &str, findings: &mut Vec<Finding>) {
    for scene in &rule.scenes {
        if !pack.scenes.contains_key(scene) {
            invalid(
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
    index: usize,
    file: &str,
    field: Option<&str>,
    message: String,
    findings: &mut Vec<Finding>,
) {
    let path = match field {
        Some(field) => format!("rules[{index}].{field}"),
        None => format!("rules[{index}]"),
    };
    findings.push(Finding::new(
        file,
        Location::Field(path),
        rules::AUTHOR_RULE_INVALID,
        message,
    ));
}
