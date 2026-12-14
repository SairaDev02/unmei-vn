//! `tokens.ron`'s `speakers` map: the style one speaker's name and prose draw
//! with (sounds and speaker style spec §4, §5, §9, §10).
//!
//! An entry's fields are the slot's own tokens replaced, so each one resolves at
//! load time like every other reference, and `tab` names a `components` entry the
//! name tab draws with in place of its tree's own. The group is read after
//! `components`, because those are what its references name. `pace`'s range and
//! the narrator's name tab are this file's own rules; a key's match needs the
//! pack's NPCs and say-lines, so [`speaker_findings`] is the check's entry point
//! for the two rules that read them, as the authoring profile's voices are.

use std::collections::{BTreeMap, HashMap};

use crate::content::{Line, Npc, Pack, Speakers};
use crate::finding::{rules, Finding, Location};

use super::caps::MAX_SPEAKERS;
use super::source::{check_relative, Source};
use super::style;
use super::tokens::{self, Color, Tokens, Typography};
use super::value::{self, Fields, Report};
use super::{sounds, UiPlugin, FOLDER};

/// The token file, relative to the plugin folder: `speakers` is a group of it.
pub(super) const FILE: &str = tokens::FILE;

/// The narrator's speaker text. It is not an NPC, so the engine's match answers
/// it as raw speaker text (spec §4).
const NARRATOR: &str = "Narrator";

/// The pace a player's time per character is multiplied by, from slowest to
/// fastest: 2.0 reveals at half speed, 0.5 at twice it (spec §5).
const PACE_MIN: f64 = 0.5;
const PACE_MAX: f64 = 2.0;

/// One speaker's style, every reference resolved. A field the entry leaves out
/// is `None`, which the drawing passes read as the slot's own token.
#[derive(Clone, Debug, PartialEq)]
pub struct SpeakerStyle {
    /// The speaker slot's colour.
    pub name_color: Option<Color>,
    /// The speaker slot's typography.
    pub name_face: Option<Typography>,
    /// The `components` token the name tab draws with, in place of `name-tab`.
    pub tab: Option<String>,
    /// The prose slot's colour.
    pub prose_color: Option<Color>,
    /// The prose slot's typography.
    pub prose_face: Option<Typography>,
    /// The player multiplies the time per character by this, and 1.0 when the
    /// entry sets none (spec §5).
    pub pace: f32,
    /// The `.ogg` file inside `ui/` a revealed character blips with (spec §6).
    pub blip: Option<String>,
}

impl Default for SpeakerStyle {
    fn default() -> Self {
        SpeakerStyle {
            name_color: None,
            name_face: None,
            tab: None,
            prose_color: None,
            prose_face: None,
            pace: 1.0,
            blip: None,
        }
    }
}

/// Read the `speakers` group, or report every entry that failed and read none:
/// a style half applied is not the style its author wrote. The group is read
/// after `components`, because an entry's `tab` names one of them.
pub(super) fn parse(
    value: ron::Value,
    group: &str,
    tokens: &Tokens,
    report: &mut Report,
) -> Option<BTreeMap<String, SpeakerStyle>> {
    let entries = tokens::token_map(value, group, report)?;
    if entries.len() > MAX_SPEAKERS {
        report.cap(format!(
            "the token file holds {} speaker styles; the cap is {MAX_SPEAKERS}",
            entries.len()
        ));
        return None;
    }
    let npcs: HashMap<String, Npc> = HashMap::new();
    let cast = Speakers::new(&npcs);
    let mut speakers = BTreeMap::new();
    let mut ok = true;
    for (key, value) in entries {
        let path = format!("{group}.{key}");
        match style(value, &key, &path, tokens, &cast, report) {
            Some(style) => {
                speakers.insert(key, style);
            }
            None => ok = false,
        }
    }
    ok.then_some(speakers)
}

fn style(
    value: ron::Value,
    key: &str,
    path: &str,
    tokens: &Tokens,
    cast: &Speakers<'_>,
    report: &mut Report,
) -> Option<SpeakerStyle> {
    let mut fields = Fields::new(value, path, report)?;
    let mut style = SpeakerStyle::default();
    let mut ok = true;

    for (name, slot) in [
        ("name_color", &mut style.name_color),
        ("prose_color", &mut style.prose_color),
    ] {
        let Some(value) = fields.take(name) else {
            continue;
        };
        let property = fields.path(name);
        match tokens::color(value, &property, tokens, report) {
            Some(color) => *slot = Some(color),
            None => ok = false,
        }
    }
    for (name, slot) in [
        ("name_face", &mut style.name_face),
        ("prose_face", &mut style.prose_face),
    ] {
        let Some(value) = fields.take(name) else {
            continue;
        };
        let property = fields.path(name);
        match style::typography(value, &property, tokens, report) {
            Some(face) => *slot = Some(face),
            None => ok = false,
        }
    }
    if let Some(value) = fields.take("tab") {
        let property = fields.path("tab");
        match tab(value, &property, tokens, report) {
            Some(name) => style.tab = Some(name),
            None => ok = false,
        }
    }
    if let Some(value) = fields.take("pace") {
        let property = fields.path("pace");
        match pace(value, &property, report) {
            Some(pace) => style.pace = pace,
            None => ok = false,
        }
    }
    if let Some(value) = fields.take("blip") {
        let property = fields.path("blip");
        match blip(value, &property, report) {
            Some(file) => style.blip = Some(file),
            None => ok = false,
        }
    }
    if !fields.finish(report, " in a speaker style") {
        ok = false;
    }
    if !ok {
        return None;
    }
    if cast.applies(key, NARRATOR) {
        narrator(&mut style, &fields, report);
    }
    Some(style)
}

/// The narrator's entry keeps its prose fields and drops the name-tab ones: it
/// has no name tab, so each one set is a warning and has no effect (spec §4).
fn narrator(style: &mut SpeakerStyle, fields: &Fields, report: &mut Report) {
    let name_tab = [
        ("name_color", style.name_color.is_some()),
        ("name_face", style.name_face.is_some()),
        ("tab", style.tab.is_some()),
    ];
    for (name, set) in name_tab {
        if !set {
            continue;
        }
        report.warn(
            &fields.path(name),
            rules::UI_SPEAKER_NO_TAB,
            format!("the narrator has no name tab, so `{name}` has no effect"),
        );
    }
    style.name_color = None;
    style.name_face = None;
    style.tab = None;
}

/// The component the name tab draws with: a `components` token's name, which is
/// how the `component` property names one rather than a `{group.name}`
/// reference.
fn tab(value: ron::Value, path: &str, tokens: &Tokens, report: &mut Report) -> Option<String> {
    let name = value::string(value, path, report)?;
    if !tokens.components.contains_key(&name) {
        report.rule(
            path,
            rules::UI_TOKEN_UNKNOWN,
            format!("there is no component named `{name}`"),
        );
        return None;
    }
    Some(name)
}

fn pace(value: ron::Value, path: &str, report: &mut Report) -> Option<f32> {
    let pace = value::number(value, path, report)?;
    if !(PACE_MIN..=PACE_MAX).contains(&pace) {
        report.rule(
            path,
            rules::UI_SPEAKER_INVALID,
            format!("a pace runs from {PACE_MIN:?} to {PACE_MAX:?}, found {pace}"),
        );
        return None;
    }
    Some(pace as f32)
}

/// A blip's path, confined before anything reads it. Its name and its header are
/// the sound file's own rules, in [`super::sounds`].
fn blip(value: ron::Value, path: &str, report: &mut Report) -> Option<String> {
    let file = value::string(value, path, report)?;
    if let Err(reason) = check_relative(&file) {
        report.rule(path, rules::UI_PATH_ESCAPE, reason);
        return None;
    }
    Some(file)
}

/// Judge every blip an entry names: the `.ogg` name and the Ogg Vorbis header a
/// sound gets, at the file the entry gives (spec §4, §9).
pub(super) fn check_files(source: &dyn Source, tokens: &Tokens, findings: &mut Vec<Finding>) {
    for style in tokens.speakers.values() {
        if let Some(blip) = &style.blip {
            sounds::check_file(source, blip, "blip", findings);
        }
    }
}

/// The findings the pack gives a plugin's speaker styles (spec §4, §10): two keys
/// that name one speaker are an error, and a key no say-line's speaker matches in
/// any scene is one warning. The error reports alone, as the profile's voices do,
/// so nothing is guessed beside it.
pub fn speaker_findings(plugin: &UiPlugin, pack: &Pack) -> Vec<Finding> {
    let cast = Speakers::new(&pack.npcs);
    let file = FOLDER.display(FILE);
    let keys: Vec<&String> = plugin.tokens.speakers.keys().collect();

    let mut findings = key_collisions(&keys, &cast, &file);
    if !findings.is_empty() {
        return findings;
    }
    for key in keys {
        if spoken(&cast, pack, key) {
            continue;
        }
        findings.push(Finding::warning(
            file.clone(),
            Location::Field(format!("speakers.{key}")),
            rules::UI_SPEAKER_UNMATCHED,
            format!("no say-line is spoken by `{key}`"),
        ));
    }
    findings
}

/// Two keys that name one speaker are one style written twice, reported on the
/// later of the two in key order.
fn key_collisions(keys: &[&String], cast: &Speakers<'_>, file: &str) -> Vec<Finding> {
    let mut findings = Vec::new();
    for (index, key) in keys.iter().enumerate() {
        let earlier = keys[..index]
            .iter()
            .find(|earlier| cast.applies(key, earlier));
        if let Some(earlier) = earlier {
            findings.push(Finding::new(
                file,
                Location::Field(format!("speakers.{key}")),
                rules::UI_SPEAKER_INVALID,
                format!("the speaker keys `{earlier}` and `{key}` name the same speaker"),
            ));
        }
    }
    findings
}

/// Whether any say-line in any scene is spoken by the speaker the key names.
fn spoken(cast: &Speakers<'_>, pack: &Pack, key: &str) -> bool {
    pack.scenes.values().any(|scene| {
        scene.lines.iter().any(|line| match line {
            Line::Say { speaker, .. } => cast.applies(key, speaker),
            _ => false,
        })
    })
}
