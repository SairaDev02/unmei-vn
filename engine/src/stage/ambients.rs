//! The stage's optional `ambients` map (stage plugin spec §9, §11): each entry
//! names a PNG inside `stage/` and the loop that animates the overlay the
//! player draws above the sprites and below the text box.
//!
//! The image follows the same confinement, PNG and cap rules as every other
//! stage image, and the loop is the shared [`super::loops`] parser and checks.
//! The map's entry cap is §11's `ambients` cap.

use std::collections::BTreeMap;

use crate::finding::{rules, Finding};
use crate::plugin_folder::Source;

use super::caps::MAX_AMBIENT_ENTRIES;
use super::images;
use super::loops::{self, Loop};
use super::motion::{entries, kind, push};

/// One `ambients` entry: the overlay image and the loop it repeats.
#[derive(Clone, Debug, PartialEq)]
pub struct Ambient {
    /// A PNG inside `stage/`, drawn stretched across the stage.
    pub image: String,
    pub motion: Loop,
}

/// The parsed `ambients` map, keyed by the name an `fx` or a background's
/// `ambient` list names.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ambients {
    entries: BTreeMap<String, Ambient>,
}

impl Ambients {
    /// The map with no entries, which is the reference stage's.
    pub const fn empty() -> Ambients {
        Ambients {
            entries: BTreeMap::new(),
        }
    }

    /// The ambient `name` names, when the map has one.
    pub fn get(&self, name: &str) -> Option<&Ambient> {
        self.entries.get(name)
    }

    /// Whether the map defines `name`.
    pub fn contains(&self, name: &str) -> bool {
        self.entries.contains_key(name)
    }

    /// The entries, in name order.
    pub fn iter(&self) -> impl Iterator<Item = (&String, &Ambient)> {
        self.entries.iter()
    }

    /// The ambient names, in order.
    pub fn ids(&self) -> impl Iterator<Item = &String> {
        self.entries.keys()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub(super) fn insert(&mut self, name: String, ambient: Ambient) {
        self.entries.insert(name, ambient);
    }
}

pub(super) fn parse(
    value: ron::Value,
    source: &dyn Source,
    file: &str,
    findings: &mut Vec<Finding>,
) -> Option<Ambients> {
    let before = findings.len();
    let raw = entries(value, "ambients", file, findings, "an ambients map")?;
    if raw.len() > MAX_AMBIENT_ENTRIES {
        push(
            findings,
            file,
            "ambients",
            rules::STAGE_CAP,
            format!(
                "the stage defines {} ambients entries; the cap is {MAX_AMBIENT_ENTRIES}",
                raw.len()
            ),
        );
        return None;
    }
    let mut ambients = Ambients::empty();
    let mut ok = true;
    for (name, value) in raw {
        match ambient(value, &name, source, file, findings) {
            Some(ambient) => ambients.insert(name, ambient),
            None => ok = false,
        }
    }
    (ok && findings.len() == before).then_some(ambients)
}

fn ambient(
    value: ron::Value,
    name: &str,
    source: &dyn Source,
    file: &str,
    findings: &mut Vec<Finding>,
) -> Option<Ambient> {
    let path = format!("ambients.{name}");
    let mut fields = entries(value, &path, file, findings, "an ambient loop")?;
    let property = format!("{path}.image");
    let image = match fields.remove("image") {
        Some(ron::Value::String(image)) => image,
        Some(other) => {
            push(
                findings,
                file,
                &property,
                rules::STAGE_PARSE,
                format!("expected a path inside `stage/`, found {}", kind(&other)),
            );
            return None;
        }
        None => {
            push(
                findings,
                file,
                &property,
                rules::STAGE_PARSE,
                "missing `image`".to_string(),
            );
            return None;
        }
    };
    let image = images::reference(image, &property, source, file, findings)?;
    let rest = ron::Value::Map(
        fields
            .into_iter()
            .map(|(field, value)| (ron::Value::String(field), value))
            .collect(),
    );
    let motion = loops::parse(rest, &path, file, findings)?;
    loops::check(name, &motion, &path, file, findings);
    Some(Ambient { image, motion })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::finding::Location;
    use crate::plugin_folder::MemorySource;
    use crate::stage::FOLDER;

    const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];

    fn source(files: &[(&str, &[u8])]) -> MemorySource {
        MemorySource::new(
            &FOLDER,
            files
                .iter()
                .map(|(path, bytes)| ((*path).to_string(), bytes.to_vec()))
                .collect(),
        )
    }

    fn image_source() -> MemorySource {
        source(&[("rain.png", PNG), ("stage.ron", b"()")])
    }

    #[test]
    fn an_ambient_parses_its_image_and_loop() {
        let source = image_source();
        let mut findings = Vec::new();
        let value = ron::from_str(
            r#"{
                "rain": (
                    image: "rain.png",
                    period_ms: 800,
                    easing: "linear",
                    keyframes: [(opacity: 0.4), (opacity: 1.0)],
                ),
            }"#,
        )
        .unwrap();
        let ambients =
            parse(value, &source, "stage/stage.ron", &mut findings).expect("the ambients parse");
        assert!(findings.is_empty(), "{findings:?}");
        let rain = ambients.get("rain").expect("rain is defined");
        assert_eq!(rain.image, "rain.png");
        assert_eq!(rain.motion.period_ms, 800);
        assert_eq!(rain.motion.keyframes.len(), 2);
        assert!(ambients.contains("rain"));
        assert!(!ambients.contains("snow"));
    }

    #[test]
    fn an_ambient_image_must_be_a_png_inside_the_folder() {
        let source = source(&[("rain.jpg", PNG), ("stage.ron", b"()")]);
        let mut findings = Vec::new();
        let value = ron::from_str(
            r#"{ "rain": (image: "rain.jpg", period_ms: 800, easing: "linear", keyframes: [()]) }"#,
        )
        .unwrap();
        assert!(parse(value, &source, "stage/stage.ron", &mut findings).is_none());
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0].rule, rules::STAGE_IMAGE_FORMAT);

        let source = image_source();
        let mut findings = Vec::new();
        let value =
            ron::from_str(r#"{ "rain": (image: "../rain.png", period_ms: 800, easing: "linear", keyframes: [()]) }"#)
                .unwrap();
        assert!(parse(value, &source, "stage/stage.ron", &mut findings).is_none());
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0].rule, rules::STAGE_PATH_ESCAPE);
        assert_eq!(
            findings[0].path,
            Location::Field("ambients.rain.image".to_string())
        );
    }

    #[test]
    fn the_ambients_map_cap_is_sixty_four_entries() {
        let source = image_source();
        let entries: Vec<String> = (0..=MAX_AMBIENT_ENTRIES)
            .map(|index| {
                format!(
                    "\"amb{index}\": (image: \"rain.png\", period_ms: 800, easing: \"linear\", keyframes: [()])"
                )
            })
            .collect();
        let value = ron::from_str(&format!("{{ {} }}", entries.join(", "))).unwrap();
        let mut findings = Vec::new();
        assert!(parse(value, &source, "stage/stage.ron", &mut findings).is_none());
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0].rule, rules::STAGE_CAP);
    }
}
