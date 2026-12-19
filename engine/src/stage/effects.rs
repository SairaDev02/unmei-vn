//! The stage file's optional `effects` map: the named one-shot tracks and state
//! toggles `fx` cues run (stage plugin spec §6, §8, §9, §11, §13).
//!
//! Every entry names a [`EffectKind`]. A `stage` or `sprite` entry reuses the
//! sprite tracks' keyframe parser, so the entry cap, the keyframe cap, the
//! duration cap, the flash cap and the rest rule are the same code as §7's
//! tracks. The four toggle kinds — `ambient_on`, `ambient_off`, `look_on` and
//! `look_off` — carry no track: they name an ambient loop or a look the stage
//! defines, and are the only kinds that leave state (§8). The `kind` string is
//! read before the rest of the entry's fields, so a kind this build does not
//! read is `stage.parse`.
//!
//! A `stage` entry with a `color` is the full-stage colour layer: the player
//! draws the colour across the whole stage and its alpha is
//! `color.a * (1 - opacity)`, so the neutral keyframe (opacity 1) is invisible
//! and the effect's required rest end is the normal nothing-on-screen state. A
//! `stage` entry without `color` animates the stage's own transform.

use std::collections::BTreeMap;

use crate::finding::{rules, Finding};
use crate::motion::Keyframe;

use super::ambients::Ambients;
use super::backgrounds::Color;
use super::caps::MAX_EFFECT_ENTRIES;
use super::looks::Looks;
use super::motion::{self, entries, keyframed, kind, push};
use super::tracks::Track;

/// What a `fx` entry does (stage plugin spec §8).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EffectKind {
    /// `fx <name>`: the whole stage, or its colour layer when `color` is set.
    Stage,
    /// `fx <name> <npc_id>`: the one NPC sprite.
    Sprite,
    /// `fx <name>`: starts the ambient loop `name`.
    AmbientOn { name: String },
    /// `fx <name>`: stops the ambient loop `name`.
    AmbientOff { name: String },
    /// `fx <name>`: switches the look `name` on, replacing any active look.
    LookOn { name: String },
    /// `fx <name>`: switches the active look off.
    LookOff,
}

impl EffectKind {
    /// The kind's authored name, as a script's arity message spells it.
    pub fn name(&self) -> &'static str {
        match self {
            EffectKind::Stage => "stage",
            EffectKind::Sprite => "sprite",
            EffectKind::AmbientOn { .. } => "ambient_on",
            EffectKind::AmbientOff { .. } => "ambient_off",
            EffectKind::LookOn { .. } => "look_on",
            EffectKind::LookOff => "look_off",
        }
    }
}

/// One `effects` entry: its kind, the keyframed track a `stage` or `sprite`
/// entry runs, and for a `stage` entry the colour that selects the full-stage
/// colour layer with `color.a * (1 - opacity)` alpha.
#[derive(Clone, Debug, PartialEq)]
pub struct Effect {
    pub kind: EffectKind,
    pub track: Option<Track>,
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

pub(super) fn parse(
    value: ron::Value,
    file: &str,
    ambients: &Ambients,
    looks: &Looks,
    findings: &mut Vec<Finding>,
) -> Option<Effects> {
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
        match effect(
            value,
            &format!("effects.{id}"),
            id.as_str(),
            file,
            ambients,
            looks,
            findings,
        ) {
            Some(effect) => effects.insert(id, effect),
            None => ok = false,
        }
    }
    (ok && findings.len() == before).then_some(effects)
}

#[allow(
    clippy::too_many_arguments,
    reason = "one effect names its path, subject and file beside the stage's ambient and look tables its toggle kinds are judged against"
)]
fn effect(
    value: ron::Value,
    path: &str,
    id: &str,
    file: &str,
    ambients: &Ambients,
    looks: &Looks,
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
    let kind_name = match kind_value {
        ron::Value::String(name) => name,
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
    if kind_name != "stage" && fields.remove("color").is_some() {
        push(
            findings,
            file,
            &color_field,
            rules::STAGE_PARSE,
            "`color` applies to a `stage` effect only".to_string(),
        );
        return None;
    }
    let toggle = matches!(
        kind_name.as_str(),
        "ambient_on" | "ambient_off" | "look_on" | "look_off"
    );
    if toggle {
        return toggle_effect(
            kind_name.as_str(),
            fields,
            path,
            file,
            ambients,
            looks,
            findings,
        );
    }
    let kind = match kind_name.as_str() {
        "stage" => EffectKind::Stage,
        "sprite" => EffectKind::Sprite,
        other => {
            push(
                findings,
                file,
                &kind_field,
                rules::STAGE_PARSE,
                format!(
                    "`{other}` is not an effect kind; the kinds are `stage`, `sprite`, `ambient_on`, `ambient_off`, `look_on` and `look_off`"
                ),
            );
            return None;
        }
    };
    let mut ok = true;
    let color = match fields.remove("color") {
        None => None,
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
    ok.then_some(Effect {
        kind,
        track: Some(track),
        color,
    })
}

/// One toggle effect's entry: the target field it must name and no track
/// field. The target is judged against the stage's ambient and look tables, so
/// a name the stage does not define is `stage.parse` at that field.
fn toggle_effect(
    kind_name: &str,
    fields: BTreeMap<String, ron::Value>,
    path: &str,
    file: &str,
    ambients: &Ambients,
    looks: &Looks,
    findings: &mut Vec<Finding>,
) -> Option<Effect> {
    let target_field = match kind_name {
        "ambient_on" | "ambient_off" => Some(("ambient", "ambient loop")),
        "look_on" => Some(("look", "look")),
        _ => None,
    };
    let mut fields = fields;
    let kind = match target_field {
        Some((field, subject)) => {
            let field_path = format!("{path}.{field}");
            let target = match fields.remove(field) {
                Some(ron::Value::String(name)) => name,
                Some(other) => {
                    push(
                        findings,
                        file,
                        &field_path,
                        rules::STAGE_PARSE,
                        format!("expected a {subject} name, found {}", kind(&other)),
                    );
                    return None;
                }
                None => {
                    push(
                        findings,
                        file,
                        &field_path,
                        rules::STAGE_PARSE,
                        format!("missing `{field}` in a `{kind_name}` effect"),
                    );
                    return None;
                }
            };
            let known = match field {
                "ambient" => ambients.contains(&target),
                _ => looks.get(&target).is_some(),
            };
            if !known {
                push(
                    findings,
                    file,
                    &field_path,
                    rules::STAGE_PARSE,
                    format!("`{target}` names no {subject} of the stage"),
                );
                return None;
            }
            match kind_name {
                "ambient_on" => EffectKind::AmbientOn { name: target },
                "ambient_off" => EffectKind::AmbientOff { name: target },
                _ => EffectKind::LookOn { name: target },
            }
        }
        None => EffectKind::LookOff,
    };
    let mut ok = true;
    for name in fields.keys() {
        push(
            findings,
            file,
            &format!("{path}.{name}"),
            rules::STAGE_PARSE,
            format!("`{name}` does not belong to a `{kind_name}` effect"),
        );
        ok = false;
    }
    ok.then_some(Effect {
        kind,
        track: None,
        color: None,
    })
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
