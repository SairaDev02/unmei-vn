//! The stage's optional `looks` map (stage plugin spec §6, §11): a named
//! stage-wide treatment — tint, brightness, saturation and vignette — applied
//! on top of the background's own and over the sprites and overlays.
//!
//! Each look's fields are the background treatment's, parsed and validated by
//! the one shared treatment pass, and the map follows the `effects` map's entry
//! cap. One look is active at a time: the player stores its name, so a look
//! lasts through background changes and scene jumps until an `fx` switches it
//! off, and a save carries it (§4).

use std::collections::BTreeMap;

use crate::finding::{rules, Finding};

use super::backgrounds::Treatment;
use super::caps::MAX_LOOK_ENTRIES;
use super::motion::{entries, push};
use super::treatment::{self, RawTreatment};

/// The parsed `looks` map, keyed by the name an `fx` names. A name the map does
/// not hold is no look, and leaves every image with no extra treatment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Looks {
    entries: BTreeMap<String, Treatment>,
}

impl Looks {
    /// The map with no entries, which is the reference stage's.
    pub const fn empty() -> Looks {
        Looks {
            entries: BTreeMap::new(),
        }
    }

    /// The treatment `name` gives, when the map has one.
    pub fn get(&self, name: &str) -> Option<&Treatment> {
        self.entries.get(name)
    }

    /// The treatment the active look `name` applies: the look's treatment when
    /// the map holds it, and the neutral treatment for no look or an unknown
    /// name.
    pub fn active(&self, name: Option<&str>) -> Treatment {
        name.and_then(|name| self.get(name))
            .copied()
            .unwrap_or(Treatment::NEUTRAL)
    }

    /// The entries, in name order.
    pub fn iter(&self) -> impl Iterator<Item = (&String, &Treatment)> {
        self.entries.iter()
    }

    /// The look names, in order.
    pub fn ids(&self) -> impl Iterator<Item = &String> {
        self.entries.keys()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub(super) fn insert(&mut self, name: String, treatment: Treatment) {
        self.entries.insert(name, treatment);
    }
}

pub(super) fn parse(value: ron::Value, file: &str, findings: &mut Vec<Finding>) -> Option<Looks> {
    let before = findings.len();
    let raw = entries(value, "looks", file, findings, "a looks map")?;
    if raw.len() > MAX_LOOK_ENTRIES {
        push(
            findings,
            file,
            "looks",
            rules::STAGE_CAP,
            format!(
                "the stage defines {} looks entries; the cap is {MAX_LOOK_ENTRIES}",
                raw.len()
            ),
        );
        return None;
    }
    let mut looks = Looks::empty();
    let mut ok = true;
    for (name, value) in raw {
        match look(value, &format!("looks.{name}"), file, findings) {
            Some(treatment) => looks.insert(name, treatment),
            None => ok = false,
        }
    }
    (ok && findings.len() == before).then_some(looks)
}

fn look(
    value: ron::Value,
    path: &str,
    file: &str,
    findings: &mut Vec<Finding>,
) -> Option<Treatment> {
    let fields = entries(value, path, file, findings, "a look")?;
    let map = ron::Value::Map(
        fields
            .into_iter()
            .map(|(name, value)| (ron::Value::String(name), value))
            .collect(),
    );
    let raw: RawTreatment = match map.into_rust() {
        Ok(raw) => raw,
        Err(error) => {
            push(
                findings,
                file,
                path,
                rules::STAGE_PARSE,
                format!("invalid RON in a look: {error}"),
            );
            return None;
        }
    };
    treatment::parse(raw, path, file, findings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::finding::Location;

    #[test]
    fn a_look_parses_the_background_treatments_fields() {
        let mut findings = Vec::new();
        let value = ron::from_str(
            r#"{
                "sepia": (
                    tint: (r: 1.0, g: 0.9, b: 0.7, a: 1.0),
                    brightness: 0.9,
                    saturation: 0.3,
                    vignette: 0.4,
                ),
                "plain": (),
            }"#,
        )
        .unwrap();
        let looks = parse(value, "stage/stage.ron", &mut findings).expect("the looks parse");
        assert!(findings.is_empty(), "{findings:?}");
        let sepia = looks.get("sepia").expect("sepia is defined");
        assert_eq!((sepia.tint.r, sepia.tint.g, sepia.tint.b), (1.0, 0.9, 0.7));
        assert_eq!((sepia.brightness, sepia.saturation), (0.9, 0.3));
        assert_eq!(sepia.vignette, 0.4);
        assert_eq!(looks.get("plain"), Some(&Treatment::NEUTRAL));
        assert_eq!(looks.active(Some("missing")), Treatment::NEUTRAL);
        assert_eq!(looks.active(None), Treatment::NEUTRAL);
    }

    #[test]
    fn a_bad_look_field_reports_at_its_path() {
        let mut findings = Vec::new();
        let value = ron::from_str("{ \"sepia\": (vignette: 1.5, brightness: 0.5) }").unwrap();
        assert!(parse(value, "stage/stage.ron", &mut findings).is_none());
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0].rule, rules::STAGE_PARSE);
        assert_eq!(
            findings[0].path,
            Location::Field("looks.sepia.vignette".to_string())
        );
    }

    #[test]
    fn an_unknown_property_in_a_look_is_a_parse_error() {
        let mut findings = Vec::new();
        let value = ron::from_str("{ \"sepia\": (glow: 1.0) }").unwrap();
        assert!(parse(value, "stage/stage.ron", &mut findings).is_none());
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0].rule, rules::STAGE_PARSE);
        assert_eq!(findings[0].path, Location::Field("looks.sepia".to_string()));
    }

    #[test]
    fn the_looks_map_cap_is_sixty_four_entries() {
        let entries: Vec<String> = (0..=MAX_LOOK_ENTRIES)
            .map(|index| format!("\"look{index}\": ()"))
            .collect();
        let value = ron::from_str(&format!("{{ {} }}", entries.join(", "))).unwrap();
        let mut findings = Vec::new();
        assert!(parse(value, "stage/stage.ron", &mut findings).is_none());
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0].rule, rules::STAGE_CAP);
    }
}
