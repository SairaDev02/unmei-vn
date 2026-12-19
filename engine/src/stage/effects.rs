//! The stage file's optional `effects` map: the named one-shot tracks `fx`
//! cues run (stage plugin spec §8, §11, §13).
//!
//! Every entry names a [`EffectKind`] and reuses the sprite tracks' keyframe
//! parser, so the entry cap, the keyframe cap, the duration cap, the flash cap
//! and the rest rule are the same code as §7's tracks. The `kind` string is
//! read before the track fields, so the ambient and look kinds of §8/§9 join
//! the one match without changing any other entry's shape; a kind this build
//! does not read is `stage.parse`.
//!
//! A `stage` entry with a `color` is the full-stage colour layer: the player
//! draws the colour across the whole stage and its alpha is
//! `color.a * (1 - opacity)`, so the neutral keyframe (opacity 1) is invisible
//! and the effect's required rest end is the normal nothing-on-screen state. A
//! `stage` entry without `color` animates the stage's own transform.

use std::collections::BTreeMap;

use crate::finding::{rules, Finding};
use crate::motion::Keyframe;

use super::caps::MAX_EFFECT_ENTRIES;
use super::description::{Color, Track};
use super::motion::{self, entries, keyframed, kind, push};

/// What a `fx` entry animates (stage plugin spec §8).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectKind {
    /// `fx <name>`: the whole stage, or its colour layer when `color` is set.
    Stage,
    /// `fx <name> <npc_id>`: the one NPC sprite.
    Sprite,
}

/// One `effects` entry: its kind, its keyframed track, and for a `stage` entry
/// the colour that selects the full-stage colour layer with `color.a *
/// (1 - opacity)` alpha.
#[derive(Clone, Debug, PartialEq)]
pub struct Effect {
    pub kind: EffectKind,
    pub track: Track,
    pub color: Option<Color>,
}

/// The parsed `effects` map, keyed by the name a script's `fx` writes.
#[derive(Clone, Debug, PartialEq)]
pub struct Effects {
    entries: BTreeMap<String, Effect>,
}

impl Effects {
    /// The map with no entries, which is the reference stage's: every `fx`
    /// names nothing and draws nothing.
    pub const fn empty() -> Effects {
        Effects {
            entries: BTreeMap::new(),
        }
    }

    /// The effect `id` names, when the map has one.
    pub fn get(&self, id: &str) -> Option<&Effect> {
        self.entries.get(id)
    }

    /// The entries, in name order.
    pub fn iter(&self) -> impl Iterator<Item = (&String, &Effect)> {
        self.entries.iter()
    }

    /// The effect names, in order.
    pub fn ids(&self) -> impl Iterator<Item = &String> {
        self.entries.keys()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub(super) fn insert(&mut self, id: String, effect: Effect) {
        self.entries.insert(id, effect);
    }
}

impl Default for Effects {
    fn default() -> Effects {
        Effects::empty()
    }
}

pub(super) fn parse(value: ron::Value, file: &str, findings: &mut Vec<Finding>) -> Option<Effects> {
    let before = findings.len();
    let raw = entries(value, "effects", file, findings, "an effects map")?;
    if raw.len() > MAX_EFFECT_ENTRIES {
        push(
            findings,
            file,
            "effects",
            rules::STAGE_CAP,
            format!(
                "the stage defines {} effects entries; the cap is {MAX_EFFECT_ENTRIES}",
                raw.len()
            ),
        );
        return None;
    }
    let mut effects = Effects::empty();
    let mut ok = true;
    for (id, value) in raw {
        match effect(value, &format!("effects.{id}"), id.as_str(), file, findings) {
            Some(effect) => effects.insert(id, effect),
            None => ok = false,
        }
    }
    (ok && findings.len() == before).then_some(effects)
}

fn effect(
    value: ron::Value,
    path: &str,
    id: &str,
    file: &str,
    findings: &mut Vec<Finding>,
) -> Option<Effect> {
    let mut fields = entries(value, path, file, findings, "an effect")?;
    let kind_field = format!("{path}.kind");
    let kind_value = match fields.remove("kind") {
        Some(value) => value,
        None => {
            push(
                findings,
                file,
                &kind_field,
                rules::STAGE_PARSE,
                "missing `kind`".to_string(),
            );
            return None;
        }
    };
    let kind = match kind_value {
        ron::Value::String(name) => match name.as_str() {
            "stage" => EffectKind::Stage,
            "sprite" => EffectKind::Sprite,
            other => {
                push(
                    findings,
                    file,
                    &kind_field,
                    rules::STAGE_PARSE,
                    format!("`{other}` is not an effect kind; the kinds are `stage` and `sprite`"),
                );
                return None;
            }
        },
        other => {
            push(
                findings,
                file,
                &kind_field,
                rules::STAGE_PARSE,
                format!("expected a kind name, found {}", kind(&other)),
            );
            return None;
        }
    };
    let color_field = format!("{path}.color");
    let mut ok = true;
    let color = match fields.remove("color") {
        None => None,
        Some(_) if kind != EffectKind::Stage => {
            push(
                findings,
                file,
                &color_field,
                rules::STAGE_PARSE,
                "`color` applies to a `stage` effect only".to_string(),
            );
            ok = false;
            None
        }
        Some(value) => match color(value, &color_field, file, findings) {
            Some(parsed) => Some(parsed),
            None => {
                ok = false;
                None
            }
        },
    };
    let mut map = ron::Map::new();
    for (name, value) in fields {
        map.insert(ron::Value::String(name), value);
    }
    let track = keyframed(ron::Value::Map(map), path, file, findings)?;
    motion::check_track_limits(id, &track, path, file, findings);
    motion::check_ends_at_rest(id, &track, path, file, findings);
    ok.then_some(Effect { kind, track, color })
}

fn color(value: ron::Value, path: &str, file: &str, findings: &mut Vec<Finding>) -> Option<Color> {
    let mut fields = entries(value, path, file, findings, "a colour")?;
    let mut ok = true;
    let mut color = Color::default();
    for (channel, slot) in [
        ("r", &mut color.r),
        ("g", &mut color.g),
        ("b", &mut color.b),
        ("a", &mut color.a),
    ] {
        let field = format!("{path}.{channel}");
        let value = match fields.remove(channel) {
            Some(value) => number(value, &field, file, findings),
            None => {
                push(
                    findings,
                    file,
                    &field,
                    rules::STAGE_PARSE,
                    format!("missing `{channel}` in a colour"),
                );
                None
            }
        };
        match value {
            Some(value) if (0.0..=1.0).contains(&value) => *slot = value as f32,
            Some(value) => {
                push(
                    findings,
                    file,
                    &field,
                    rules::STAGE_PARSE,
                    format!("a colour channel runs from 0 to 1, found {value}"),
                );
                ok = false;
            }
            None => ok = false,
        }
    }
    for name in fields.keys() {
        push(
            findings,
            file,
            &format!("{path}.{name}"),
            rules::STAGE_PARSE,
            format!("unknown property `{name}` in a colour"),
        );
        ok = false;
    }
    ok.then_some(color)
}

fn number(value: ron::Value, path: &str, file: &str, findings: &mut Vec<Finding>) -> Option<f64> {
    match value {
        ron::Value::Number(number) => {
            let number = number.into_f64();
            if number.is_finite() {
                Some(number)
            } else {
                push(
                    findings,
                    file,
                    path,
                    rules::STAGE_PARSE,
                    format!("expected a finite number, found {number}"),
                );
                None
            }
        }
        other => {
            push(
                findings,
                file,
                path,
                rules::STAGE_PARSE,
                format!("expected a number, found {}", kind(&other)),
            );
            None
        }
    }
}

/// A flash keyframe's opacity is the inverse of the colour layer's alpha, so a
/// neutral keyframe draws nothing (see the module documentation).
pub fn color_layer_alpha(color: Color, frame: Keyframe) -> f32 {
    color.a * (1.0 - frame.opacity).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_layer_is_invisible_at_the_neutral_keyframe() {
        let white = Color::WHITE;
        assert_eq!(color_layer_alpha(white, Keyframe::REST), 0.0);
        let shown = Keyframe {
            opacity: 0.0,
            ..Keyframe::REST
        };
        assert_eq!(color_layer_alpha(white, shown), 1.0);
        let half = Keyframe {
            opacity: 0.5,
            ..Keyframe::REST
        };
        assert_eq!(color_layer_alpha(white, half), 0.5);
    }
}
