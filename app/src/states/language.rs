use unmei_engine::keiko::{Header, HeaderLine};
use unmei_engine::Pack;

use super::{Fixture, Outcome, Plan};

pub(super) fn set_language(fixtures: &mut [Fixture], tag: &str) {
    for fixture in fixtures {
        let Outcome::Case(case) = &mut fixture.outcome else {
            continue;
        };
        for line in &mut case.headers {
            line.line += 1;
        }
        for line in &mut case.steps {
            line.line += 1;
        }
        case.headers.insert(
            0,
            HeaderLine {
                line: 2,
                header: Header::Setting {
                    key: "language".to_string(),
                    value: tag.to_string(),
                },
            },
        );
    }
}

pub(super) fn translated_speaker(pack: &Pack, request: &Plan, speaker: &str) -> String {
    match (&request.catalog, request.language.as_deref()) {
        (Some(catalog), Some(active)) => catalog.speaker_name(Some(active), pack, speaker),
        _ => speaker.to_string(),
    }
}

pub(super) fn translated_choices(
    request: &Plan,
    scene_id: &str,
    options: &[String],
) -> Vec<String> {
    match (&request.catalog, request.language.as_deref()) {
        (Some(catalog), Some(active)) => options
            .iter()
            .map(|source| catalog.choice_text(Some(active), scene_id, source))
            .collect(),
        _ => options.to_vec(),
    }
}
