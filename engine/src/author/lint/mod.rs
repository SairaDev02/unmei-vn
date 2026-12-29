//! The profile's lint rules, validated once and evaluated against a say-line's
//! text (authoring-profile spec §3, §6).
//!
//! [`validate`] judges each rule's own fields before any line is read, as part of
//! the profile's own load, and an error there fails the profile, so no line is
//! judged beside a guess (§11 rule 10). The rules that pass are evaluated by
//! [`Linter`]: the check drives it over every say-line of every parsed scene, and
//! `unmei author draft` calls it on the lines it drafted, where a rule set
//! `in_check: false` still applies. A break is one finding per rule per line.
//!
//! The matchers live here beside the kinds' evaluation, the forbidden
//! punctuation forms are [`punctuation`]'s, and a `pattern` rule's compiled
//! expression is [`pattern`]'s.

mod pattern;
mod punctuation;
mod validation;

pub use self::pattern::{MAX_MESSAGE_CHARS, MAX_REGEX_BYTES, MAX_REGEX_CHARS};

use std::collections::BTreeMap;

use crate::content::{Line, Pack, Speakers};
use crate::finding::{rules, sort_findings, Finding, Location, Severity};
use crate::lang::LangOutcome;

use self::pattern::Pattern;
use self::punctuation::Punctuation;
use super::profile::{Profile, Rule};
use super::AuthorProfile;

/// One rule a say-line breaks: the rule's finding id and the message the check
/// reports or a draft rejection carries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Break {
    /// The rule's id, one of spec §8's lint ids.
    pub rule: &'static str,
    /// The message naming what the line does and what the rule allows.
    pub message: String,
}

/// A profile's rules, validated before the profile loaded and ready to judge
/// say-lines (spec §3). Its filters read the pack's speakers through the
/// family's speaker match.
pub struct Linter<'a> {
    speakers: Speakers<'a>,
    rules: &'a [ValidatedRule],
}

/// One rule whose own fields are valid, with the filters that decide the lines
/// it judges.
#[derive(Clone, Debug)]
pub(super) struct ValidatedRule {
    kind: Kind,
    /// The speaker keys the rule applies to; empty means every speaker.
    only_speakers: Vec<String>,
    /// The scene ids the rule applies to; empty means every scene.
    only_scenes: Vec<String>,
    /// Whether the check lints with it; `false` shapes drafts only.
    in_check: bool,
}

impl PartialEq for ValidatedRule {
    fn eq(&self, other: &ValidatedRule) -> bool {
        self.kind == other.kind
            && self.only_speakers == other.only_speakers
            && self.only_scenes == other.only_scenes
            && self.in_check == other.in_check
    }
}

impl<'a> Linter<'a> {
    /// The rules a validated profile carries, ready to judge a line of `pack`.
    /// Every rule was judged when the profile loaded (spec §3), so nothing here
    /// can refuse one.
    pub fn new(profile: &'a AuthorProfile, pack: &'a Pack) -> Linter<'a> {
        Linter {
            speakers: Speakers::new(&pack.npcs),
            rules: &profile.validated,
        }
    }

    /// The rules of one translation language's entry, ready to judge a
    /// translated line of `pack`, or `None` when the profile has no entry for
    /// that tag.
    pub fn translation(
        profile: &'a AuthorProfile,
        tag: &str,
        pack: &'a Pack,
    ) -> Option<Linter<'a>> {
        let translation = profile.translations.get(tag)?;
        Some(Linter {
            speakers: Speakers::new(&pack.npcs),
            rules: &translation.validated,
        })
    }

    /// What one say-line breaks under every rule whose filters apply, the ones
    /// set `in_check: false` included: the draft gate's judgement (spec §5).
    pub fn judge(&self, scene: &str, speaker: &str, text: &str) -> Vec<Break> {
        self.judge_where(scene, speaker, text, |_| true)
    }

    /// What one say-line breaks under the rules the check lints with, which are
    /// every rule but those set `in_check: false` (spec §3, §6).
    pub fn judge_in_check(&self, scene: &str, speaker: &str, text: &str) -> Vec<Break> {
        self.judge_where(scene, speaker, text, |rule| rule.in_check)
    }

    fn judge_where(
        &self,
        scene: &str,
        speaker: &str,
        text: &str,
        keep: impl Fn(&ValidatedRule) -> bool,
    ) -> Vec<Break> {
        let mut folded = None;
        self.rules
            .iter()
            .filter(|rule| keep(rule))
            .filter(|rule| rule.applies(&self.speakers, scene, speaker))
            .filter_map(|rule| rule.judge(&self.speakers, speaker, text, &mut folded))
            .collect()
    }

    /// Every rule whose `scenes` filter takes `scene`, restated as one plain
    /// instruction a drafting prompt can carry (spec §5). The rules set
    /// `in_check: false` are included, because they shape drafts; a rule whose
    /// `speakers` filter is set says so in its own instruction.
    pub fn scene_rules(&self, scene: &str) -> Vec<String> {
        self.rules
            .iter()
            .filter(|rule| rule.in_scene(scene))
            .map(ValidatedRule::instruction)
            .collect()
    }
}

impl ValidatedRule {
    /// Whether the `scenes` filter takes this scene; empty means every scene
    /// (spec §3).
    fn in_scene(&self, scene: &str) -> bool {
        self.only_scenes.is_empty() || self.only_scenes.iter().any(|id| id.as_str() == scene)
    }

    /// This rule as the plain instruction a drafting prompt states (spec §5),
    /// with the `speakers` filter named for the model that cannot know which
    /// speaker it will write.
    fn instruction(&self) -> String {
        let mut text = self.kind.instruction();
        if !self.only_speakers.is_empty() {
            text.push_str(&format!(
                " This rule applies only to lines spoken by {}.",
                quoted_keys(&self.only_speakers)
            ));
        }
        text
    }

    /// Whether the `speakers` and `scenes` filters both take this line (spec §3).
    fn applies(&self, speakers: &Speakers, scene: &str, speaker: &str) -> bool {
        let by_speaker = self.only_speakers.is_empty()
            || self
                .only_speakers
                .iter()
                .any(|key| speakers.applies(key, speaker));
        self.in_scene(scene) && by_speaker
    }

    /// The message a break carries, when the line breaks this rule.
    fn judge(
        &self,
        speakers: &Speakers,
        speaker: &str,
        text: &str,
        folded: &mut Option<String>,
    ) -> Option<Break> {
        let message = match &self.kind {
            Kind::MaxLength { max } => over_length(*max, text),
            Kind::Banned {
                words,
                folded: lowered,
                case_sensitive,
                whole_words,
            } => banned(words, lowered, *case_sensitive, *whole_words, text, folded),
            Kind::Speakers { allowed } => speaker_not_allowed(allowed, speakers, speaker),
            Kind::Punctuation(settings) => settings.breaks(text),
            Kind::Pattern(pattern) => pattern.breaks(text),
        }?;
        Some(Break {
            rule: self.kind.id(),
            message,
        })
    }
}

/// What one rule rejects, with its kind's fields as the evaluation reads them.
#[derive(Clone, Debug, PartialEq)]
enum Kind {
    MaxLength {
        max: usize,
    },
    Banned {
        words: Vec<String>,
        folded: Vec<String>,
        case_sensitive: bool,
        whole_words: bool,
    },
    Speakers {
        allowed: Vec<String>,
    },
    Punctuation(Punctuation),
    Pattern(Pattern),
}

impl Kind {
    /// The lint id a break under this kind reports (spec §8).
    fn id(&self) -> &'static str {
        match self {
            Kind::MaxLength { .. } => rules::AUTHOR_LINT_LENGTH,
            Kind::Banned { .. } => rules::AUTHOR_LINT_BANNED,
            Kind::Speakers { .. } => rules::AUTHOR_LINT_SPEAKER,
            Kind::Punctuation(_) => rules::AUTHOR_LINT_PUNCTUATION,
            Kind::Pattern(_) => rules::AUTHOR_LINT_PATTERN,
        }
    }

    /// This kind's demand as one plain instruction (spec §5), in the wording a
    /// drafting prompt restates a rule in.
    fn instruction(&self) -> String {
        match self {
            Kind::MaxLength { max } => format!("Keep every line to at most {max} characters."),
            Kind::Banned {
                words,
                case_sensitive,
                whole_words,
                ..
            } => banned_instruction(words, *case_sensitive, *whole_words),
            Kind::Speakers { allowed } => format!(
                "Never use a speaker other than {}; `Narrator` may always speak.",
                quoted_keys(allowed)
            ),
            Kind::Punctuation(settings) => settings.instruction(),
            Kind::Pattern(pattern) => pattern.instruction(),
        }
    }
}

/// A rule's keys as an instruction names them: `` `ace`, `Teacher` ``.
fn quoted_keys(keys: &[String]) -> String {
    keys.iter()
        .map(|key| format!("`{key}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The source rules and every translation's rules, compiled when the profile
/// loaded.
pub(super) struct ValidatedRules {
    pub(super) source: Vec<ValidatedRule>,
    pub(super) translations: BTreeMap<String, Vec<ValidatedRule>>,
}

fn validated(rule: &Rule, kind: Kind) -> ValidatedRule {
    ValidatedRule {
        kind,
        only_speakers: rule.speakers.clone(),
        only_scenes: rule.scenes.clone(),
        in_check: rule.in_check,
    }
}

/// Judge every rule of a profile whose other rules passed, returning them ready
/// to judge a line or the findings that make the profile fail. `pack` is `None`
/// when the caller holds no loaded pack; §3's `scenes` entries are then not
/// judged, and no line is linted either.
pub(super) fn validate(
    profile: &Profile,
    pack: Option<&Pack>,
    file: &str,
    findings: &mut Vec<Finding>,
) -> Option<ValidatedRules> {
    let mut source = Vec::with_capacity(profile.rules.len());
    for (index, rule) in profile.rules.iter().enumerate() {
        let Some(kind) =
            validation::check(index, rule, pack, file, validation::Scope::Source, findings)
        else {
            continue;
        };
        source.push(validated(rule, kind));
    }
    let mut translations = BTreeMap::new();
    for (tag, translation) in &profile.translations {
        let mut rules = Vec::with_capacity(translation.rules.len());
        for (index, rule) in translation.rules.iter().enumerate() {
            let Some(kind) = validation::check(
                index,
                rule,
                pack,
                file,
                validation::Scope::Translation(tag),
                findings,
            ) else {
                continue;
            };
            rules.push(validated(rule, kind));
        }
        translations.insert(tag.clone(), rules);
    }
    if findings
        .iter()
        .any(|finding| finding.severity == Severity::Error)
    {
        sort_findings(findings);
        return None;
    }
    Some(ValidatedRules {
        source,
        translations,
    })
}

/// The lint findings a loaded pack gives a loaded profile (spec §3, §6): every
/// say-line of every parsed scene is linted by each rule in check whose filters
/// apply.
pub(super) fn findings(profile: &AuthorProfile, pack: &Pack) -> Vec<Finding> {
    let linter = Linter::new(profile, pack);
    let mut findings = Vec::new();
    for (scene_id, scene) in &pack.scenes {
        let file = format!("scenes/{scene_id}.unmei");
        for (index, line) in scene.lines.iter().enumerate() {
            let Line::Say { speaker, text } = line else {
                continue;
            };
            for broken in linter.judge_in_check(scene_id, speaker, text) {
                findings.push(Finding::warning_at_line(
                    &file,
                    scene.source_line(index),
                    broken.rule,
                    broken.message,
                ));
            }
        }
    }
    sort_findings(&mut findings);
    findings
}

/// The lint findings a loaded set of languages gives a loaded profile:
/// each valid `lang/<tag>/scenes/*.ron` say-line is linted by the rules of
/// `translations.<tag>` in check (language-pack spec §11, §14 rule 13).
pub(super) fn translation_findings(
    profile: &AuthorProfile,
    pack: &Pack,
    languages: &LangOutcome,
) -> Vec<Finding> {
    let Some(languages) = languages.languages() else {
        return Vec::new();
    };
    let mut findings = Vec::new();
    for (tag, language) in languages {
        let Some(linter) = Linter::translation(profile, tag.as_str(), pack) else {
            continue;
        };
        for (scene_id, translation) in &language.scenes {
            let file = format!("lang/{tag}/scenes/{scene_id}.ron");
            for ((speaker, source_text), text) in &translation.say {
                for broken in linter.judge_in_check(scene_id, speaker, text) {
                    findings.push(Finding::warning(
                        file.clone(),
                        Location::Field(format!("say[\"{speaker}\", \"{source_text}\"]")),
                        broken.rule,
                        broken.message,
                    ));
                }
            }
        }
    }
    sort_findings(&mut findings);
    findings
}

/// `max_length`: the line holds more than `max` Unicode scalar values, so a
/// combining mark counts as one (spec §3).
fn over_length(max: usize, text: &str) -> Option<String> {
    let count = text.chars().count();
    (count > max)
        .then(|| format!("the line holds {count} Unicode scalar values; the rule allows {max}"))
}

/// `banned`: the first entry the text carries, as the profile spells it. The
/// line is folded once for the rule, however many entries it tests against it.
fn banned(
    words: &[String],
    folded: &[String],
    case_sensitive: bool,
    whole_words: bool,
    text: &str,
    text_folded: &mut Option<String>,
) -> Option<String> {
    let lowered = if case_sensitive {
        None
    } else {
        Some(
            text_folded
                .get_or_insert_with(|| text.to_lowercase())
                .as_str(),
        )
    };
    words
        .iter()
        .zip(folded)
        .find(|(spelled, entry)| {
            occurs(
                spelled.as_str(),
                entry.as_str(),
                case_sensitive,
                whole_words,
                text,
                lowered,
            )
        })
        .map(|(spelled, _)| format!("the line contains the banned entry `{spelled}`"))
}

/// The same rule as a prompt states it (spec §5). Only the settings that move
/// off the default need saying; the default already forbids nothing more.
fn banned_instruction(words: &[String], case_sensitive: bool, whole_words: bool) -> String {
    let mut text = format!(
        "Never use any of these banned entries: {}.",
        quoted_keys(words)
    );
    if !whole_words {
        text.push_str(" An entry counts inside a longer word too.");
    }
    if case_sensitive {
        text.push_str(" Only the spelling as written counts.");
    }
    text
}

/// Whether `word` occurs in `text`, at a word boundary when `whole_words` asks
/// and ignoring case unless `case_sensitive` does. An empty entry occurs
/// nowhere, since it would otherwise break every line. `folded` is the entry
/// lowercased and `lowered` the line lowercased, both ready for the match.
fn occurs(
    word: &str,
    folded: &str,
    case_sensitive: bool,
    whole_words: bool,
    text: &str,
    lowered: Option<&str>,
) -> bool {
    let (Some(first), Some(last)) = (word.chars().next(), word.chars().next_back()) else {
        return false;
    };
    let (text, word) = if case_sensitive {
        (text, word)
    } else {
        (lowered.unwrap_or(text), folded)
    };
    if !whole_words {
        return text.contains(word);
    }
    text.match_indices(word).any(|(offset, _)| {
        let before = text[..offset].chars().next_back();
        let after = text[offset + word.len()..].chars().next();
        bounded(first, before) && bounded(last, after)
    })
}

/// Whether the entry's edge sits on a word boundary: a word character there must
/// face a character that is not part of a word, and the text's own edge is one.
fn bounded(edge: char, neighbour: Option<char>) -> bool {
    !is_word(edge) || neighbour.is_none_or(|next| !is_word(next))
}

/// Whether a character is part of a word for Unicode's word boundaries: a
/// letter, a digit or an underscore, an apostrophe inside a contraction, or a
/// combining mark that continues the letter before it. A contraction is
/// therefore one word, so a banned `don` does not match `don't`, and a letter
/// with a combining mark is one word too (spec §3). A run of Chinese or Japanese
/// characters is also one word, which is why such a pack sets
/// `whole_words: false`.
fn is_word(character: char) -> bool {
    character.is_alphanumeric()
        || matches!(character, '_' | '\'' | '\u{2019}')
        || is_combining_mark(character)
}

/// Whether the character is a combining mark, which modifies the character
/// before it rather than standing as a word of its own. The blocks are the ones
/// a Latin-script pack meets; a script whose marks fall outside them (Devanagari,
/// Hebrew, Arabic) reads each mark as a boundary, so such a pack sets
/// `whole_words: false` as it does for a script without spaces.
fn is_combining_mark(character: char) -> bool {
    matches!(
        character as u32,
        0x0300..=0x036F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF | 0xFE20..=0xFE2F
    )
}

/// `speakers`: the line's speaker is neither `Narrator` nor one the `allowed`
/// keys match (spec §3, §11 rule 8). `Narrator` goes through the same match,
/// which reads it as the raw speaker text it is.
fn speaker_not_allowed(allowed: &[String], speakers: &Speakers, speaker: &str) -> Option<String> {
    let narrates = speakers.applies("Narrator", speaker);
    let matches = allowed.iter().any(|key| speakers.applies(key, speaker));
    if narrates || matches {
        return None;
    }
    Some(format!(
        "the line is spoken by `{speaker}`; the rule allows {}",
        quoted_keys(allowed)
    ))
}
